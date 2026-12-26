//! Persist a Scene plus explicit FrameOptions without changing legacy Scene JSON.
//! Keep-world hierarchy operations stage both data and evaluation options.
use crate::{Scene,frame::{FrameRuntime,FrameOptions,FrameDemand},persistence::{write_json_atomic,read_json_bounded}};
use aether_core::{AetherError,ObjectId};
use aether_math::{Mat4,Transform};
use serde::{Deserialize,Serialize};
use std::collections::BTreeSet;
use std::path::Path;
fn bad(s:impl Into<String>)->AetherError{AetherError::InvalidInput(s.into())}
const VERSION:&str="aether.frame/0.1";

#[derive(Debug,Clone,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FrameDocument {
    pub schema_version:String,
    pub scene:Scene,
    pub options:FrameOptions,
}
impl FrameDocument {
    pub fn new(scene:Scene)->Self{Self{schema_version:VERSION.into(),scene,options:FrameOptions::default()}}
    fn evaluated_matrices(&self)->Result<FrameRuntime,AetherError>{
        if self.schema_version!=VERSION{return Err(bad("Unsupported frame document schema"))}
        self.scene.validate_datablocks()?;
        let mut done=BTreeSet::new();let mut path=BTreeSet::new();
        fn visit(id:ObjectId,doc:&FrameDocument,done:&mut BTreeSet<ObjectId>,path:&mut BTreeSet<ObjectId>)->Result<(),AetherError>{
            if done.contains(&id){return Ok(())}
            if path.len()>=64||!path.insert(id){return Err(bad("Recursive or excessive collection instance document"))}
            let c=doc.options.collections.get(&id).ok_or_else(||bad("Missing instance collection"))?;
            if !doc.scene.objects.contains_key(&id)||c.offset.iter().any(|v|!v.is_finite()){return Err(bad("Invalid collection object or offset"))}
            let mut members=BTreeSet::new();
            for &member in &c.members{
                if !members.insert(member)||!doc.scene.objects.contains_key(&member){return Err(bad("Missing/duplicate collection member"))}
                if doc.options.collections.contains_key(&member){visit(member,doc,done,path)?;}
            }
            path.remove(&id);done.insert(id);Ok(())
        }
        for &id in self.options.collections.keys(){visit(id,self,&mut done,&mut path)?;}
        let mut rt=FrameRuntime::default();
        rt.evaluate_demand(&self.scene,&self.options,&FrameDemand{include_instances:true,..Default::default()},1)?;
        Ok(rt)
    }
    pub fn validate(&self)->Result<(),AetherError>{self.evaluated_matrices().map(|_|())}
    pub fn save_json_atomic(&self,path:&Path)->Result<(),AetherError>{
        self.validate()?;
        write_json_atomic(self,path)
    }
    pub fn load_json_checked(path:&Path,max_bytes:u64)->Result<Self,AetherError>{
        let doc:Self=read_json_bounded(path,max_bytes)?;
        doc.validate()?;
        Ok(doc)
    }
    /// Keep a child's evaluated world matrix at the scene's current frame. The
    /// new parent inverse stores an affine factor, not a guessed TRS projection.
    /// Full descendant/constraint matrix equality checked before commit.
    pub fn reparent_keep_world(&mut self,child:ObjectId,parent:Option<ObjectId>)->Result<(),AetherError>{
        let src=self.evaluated_matrices()?;
        let obj=self.scene.objects.get(&child).ok_or_else(||bad("Missing child"))?;
        if obj.parent==parent{return Ok(())}
        let old_factor=if let Some(old_parent)=obj.parent {
            src.matrix(old_parent).ok_or_else(||bad("Missing old parent transform"))?
                .mul_mat(self.options.parent_inverse.get(&child).copied().unwrap_or(Mat4::IDENTITY))
        }else{Mat4::IDENTITY};
        let mut next=self.clone();
        if let Some(parent)=parent {
            let new_parent_inv=src.matrix(parent).ok_or_else(||bad("Missing new parent transform"))?
                .inverse_affine().ok_or_else(||bad("Singular new parent transform"))?;
            next.options.parent_inverse.insert(child,new_parent_inv.mul_mat(old_factor));
        }else{
            // No parent inverse is applied when parent=None. An arbitrary sheared
            // basis or channel-track rewrite would require a distinct bake action.
            if next.options.tracks.get(&child).is_some_and(|k|!k.is_empty()){
                return Err(bad("Keep-world unparent on keyed object requires explicit animation bake"))
            }
            next.scene.objects.get_mut(&child).unwrap().transform=
                crate::join::exact_trs(old_factor.mul_mat(obj.transform.to_matrix()))?;
            next.options.parent_inverse.remove(&child);
        }
        next.scene.set_parent(child,parent)?;
        let dst=next.evaluated_matrices()?;
        for &id in self.scene.objects.keys(){
            if !same_matrix(src.matrix(id).unwrap(),dst.matrix(id).unwrap()){
                return Err(bad("Reparenting cannot preserve all evaluated world matrices"))
            }
        }
        *self=next;Ok(())
    }
    /// Bake raw local basis into a single-user mesh (or empty) while preserving
    /// child world transforms via persistent child parent-inverse matrices.
    /// The active's keyed or constrained transforms require explicit bake context;
    /// this path never silently discards them.
    pub fn apply_transform_keep_children(&mut self,active:ObjectId)->Result<(),AetherError>{
        let before=self.evaluated_matrices()?;
        let obj=self.scene.objects.get(&active).ok_or_else(||bad("Missing active object"))?;
        if self.options.tracks.get(&active).is_some_and(|k|!k.is_empty())||
           self.options.copy_location.get(&active).is_some_and(|c|!c.is_empty())||
           self.scene.has_effective_object_constraints_in_ancestry(active)?{
            return Err(bad("Active animated/constrained apply transform requires explicit bake"))
        }
        let basis=obj.transform.to_matrix();
        let name=obj.name.clone();
        if self.scene.objects.values().filter(|o|o.name==name).count()!=1{return Err(bad("Ambiguous active object name"))}
        let mut next=self.clone();
        let direct:Vec<_>=next.scene.objects.values().filter(|o|o.parent==Some(active)).map(|o|o.id).collect();
        let mut descendants=BTreeSet::new();
        let mut q=direct.clone();
        while let Some(child)=q.pop(){
            if descendants.insert(child){
                q.extend(next.scene.objects.values().filter(|o|o.parent==Some(child)).map(|o|o.id));
            }
        }
        // Unlink only transiently in the staged scene. Scene::apply_transform's
        // standalone exact-TRS child path is deliberately bypassed; we restore all
        // direct parents with full inverse factors before validation/publication.
        for &id in &direct{next.scene.objects.get_mut(&id).unwrap().parent=None;}
        next.scene.apply_transform(&name)?;
        for &id in &direct{
            next.scene.objects.get_mut(&id).unwrap().parent=Some(active);
            let old_inverse=self.options.parent_inverse.get(&id).copied().unwrap_or(Mat4::IDENTITY);
            next.options.parent_inverse.insert(id,basis.mul_mat(old_inverse));
        }
        if next.scene.objects[&active].transform!=Transform::default(){return Err(bad("Active transform not applied"))}
        let after=next.evaluated_matrices()?;
        for id in descendants{
            if !same_matrix(before.matrix(id).unwrap(),after.matrix(id).unwrap()){
                return Err(bad("Child constraints prevent keep-world transform application"))
            }
        }
        *self=next;Ok(())
    }
}
fn same_matrix(a:Mat4,b:Mat4)->bool{
    a.m.iter().flatten().zip(b.m.iter().flatten()).all(|(x,y)|(x-y).abs()<=1e-8*x.abs().max(1.))
}
