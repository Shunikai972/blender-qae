//! Canonical ordered object constraint records. First supported WORLD-space
//! Copy Location; editable base transforms never baked by adding a constraint.
use crate::{Scene,frame::{FrameRuntime,FrameOptions,FrameDemand}};
use aether_core::{AetherError,ConstraintId,ObjectId,IdAllocator};
use aether_depsgraph::evaluation::EvaluationGraph;
use aether_geometry::Mesh;
use aether_math::Mat4;
use serde::{Deserialize,Serialize};
use std::collections::{BTreeMap,BTreeSet};
fn bad(s:impl Into<String>)->AetherError{AetherError::InvalidInput(s.into())}
const MAX_STACK:usize=4096;

#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CopyLocationConfig{
    pub target:Option<ObjectId>,pub axes:[bool;3],pub invert:[bool;3],pub use_offset:bool,
}
impl Default for CopyLocationConfig{fn default()->Self{Self{target:None,axes:[true;3],invert:[false;3],use_offset:false}}}
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
#[serde(tag="type",content="settings",rename_all="SCREAMING_SNAKE_CASE",deny_unknown_fields)]
pub enum ObjectConstraintKind{CopyLocation(CopyLocationConfig)}
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ObjectConstraintRecord {
    pub id:ConstraintId,pub name:String,pub mute:bool,
    #[serde(deserialize_with="deserialize_influence")]
    pub influence:f64,pub kind:ObjectConstraintKind,
}
// Blender backing storage is binary32. Deserialize through f64 first so
// malformed out-of-range values are not rounded into a valid range, then
// canonicalize a valid persisted number to its actual binary32 value.
fn deserialize_influence<'de,D:serde::Deserializer<'de>>(d:D)->Result<f64,D::Error>{
    let v=f64::deserialize(d)?;
    if !v.is_finite()||!(0.0..=1.0).contains(&v){return Err(serde::de::Error::custom("Invalid persisted constraint influence"))}
    Ok((v as f32) as f64)
}
impl ObjectConstraintRecord{
    pub fn target(&self)->Option<ObjectId>{match &self.kind{ObjectConstraintKind::CopyLocation(c)=>c.target}}
    pub fn is_effective(&self)->bool{
        !self.mute&&self.influence>0.&&match &self.kind{ObjectConstraintKind::CopyLocation(c)=>c.target.is_some()&&c.axes.iter().any(|&v|v)}
    }
    fn clear_target(&mut self){match &mut self.kind{ObjectConstraintKind::CopyLocation(c)=>c.target=None}}
}
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ConstraintEditOutcome{pub changed:bool,pub target_applied:bool,pub record:ObjectConstraintRecord}
fn valid_name(name:&str)->bool{!name.is_empty()&&name.len()<=63&&!name.contains('\0')}
fn unique_name(requested:&str,list:&[ObjectConstraintRecord],except:Option<ConstraintId>)->Result<String,AetherError>{
    if !valid_name(requested){return Err(bad("Invalid constraint name"))}
    let used:BTreeSet<_>=list.iter().filter(|c|Some(c.id)!=except).map(|c|c.name.as_str()).collect();
    if !used.contains(requested){return Ok(requested.to_owned())}
    let (base,start)=requested.rsplit_once('.').and_then(|(base,suffix)|{
        if base.is_empty()||suffix.is_empty()||!suffix.bytes().all(|b|b.is_ascii_digit()){None}else{suffix.parse::<u32>().ok().map(|n|(base,n))}
    }).unwrap_or((requested,0));
    for i in 1..=MAX_STACK+1{
        let n=start.checked_add(i as u32).ok_or_else(||bad("Constraint name suffix overflow"))?;
        let name=format!("{base}.{n:03}");
        if !valid_name(&name){return Err(bad("Constraint unique name exceeds byte budget"))}
        if !used.contains(name.as_str()){return Ok(name)}
    }
    Err(bad("Constraint name space exhausted"))
}
fn alloc(allocator:&mut IdAllocator)->Result<ConstraintId,AetherError>{
    if allocator.peek_next()==0||allocator.peek_next()>=u64::MAX-1{return Err(bad("Constraint ID allocator exhausted"))}
    Ok(ConstraintId(allocator.next_raw()))
}
impl Scene{
    pub fn constraints_for(&self,owner:ObjectId)->Result<&[ObjectConstraintRecord],AetherError>{
        if !self.objects.contains_key(&owner){return Err(bad("Missing constraint owner"))}
        Ok(self.object_constraints.get(&owner).map(Vec::as_slice).unwrap_or_default())
    }
    fn validate_constraint_records(&self,map:&BTreeMap<ObjectId,Vec<ObjectConstraintRecord>>,allocator:&IdAllocator)->Result<(),AetherError>{
        if map.is_empty(){return Ok(())}
        let mut ids=BTreeSet::from([self.id.0]);let mut meshes=BTreeSet::new();
        for (&id,o) in &self.objects{
            if id.0==0||id!=o.id||!ids.insert(id.0)||o.mesh_id.0==0{return Err(bad("Invalid identity during constraint validation"))}
            meshes.insert(o.mesh_id.0);
            for m in &o.modifiers{if m.id.0==0||!ids.insert(m.id.0){return Err(bad("Invalid modifier identity during constraint validation"))}}
        }
        for id in meshes{if !ids.insert(id){return Err(bad("Overlapping identity during constraint validation"))}}
        for (&owner,stack) in map{
            if !self.objects.contains_key(&owner)||stack.is_empty()||stack.len()>MAX_STACK{return Err(bad("Invalid persistent constraint stack owner/size"))}
            let mut names=BTreeSet::new();
            for c in stack{
                if c.id.0==0||!ids.insert(c.id.0)||!valid_name(&c.name)||!names.insert(&c.name)||!c.influence.is_finite()||!(0.0..=1.0).contains(&c.influence)||(c.influence as f32) as f64!=c.influence{
                    return Err(bad("Invalid persistent constraint identity/name/influence"))
                }
                if c.target().is_some_and(|id|id==owner||!self.objects.contains_key(&id)){return Err(bad("Invalid persistent constraint target"))}
            }
        }
        let latest=ids.last().copied().unwrap_or(0);
        if allocator.peek_next()<=latest||allocator.peek_next()==u64::MAX{return Err(bad("Persistent constraint ID allocator collision or exhaustion"))}
        Ok(())
    }
    fn validate_constraint_state(&self,map:&BTreeMap<ObjectId,Vec<ObjectConstraintRecord>>,allocator:&IdAllocator,parent_override:Option<(ObjectId,Option<ObjectId>)>)->Result<(),AetherError>{
        self.validate_constraint_records(map,allocator)?;
        if map.is_empty(){return Ok(())}
        let mut topology=BTreeMap::new();
        for (&id,o) in &self.objects{
            let parent=match parent_override{Some((child,parent)) if child==id=>parent,_=>o.parent};
            let mut deps=BTreeSet::new();if let Some(p)=parent{deps.insert(p);}
            if let Some(stack)=map.get(&id){deps.extend(stack.iter().filter(|c|c.is_effective()).filter_map(ObjectConstraintRecord::target));}
            topology.insert(id,deps);
        }
        let mut graph=EvaluationGraph::<ObjectId,()>::default();graph.replace_topology(topology)?;Ok(())
    }
    pub(crate) fn validate_object_constraint_records(&self)->Result<(),AetherError>{self.validate_constraint_records(&self.object_constraints,&self.allocator)}
    pub fn validate_object_constraints(&self)->Result<(),AetherError>{self.validate_constraint_state(&self.object_constraints,&self.allocator,None)}
    pub(crate) fn validate_constraints_parent_override(&self,child:ObjectId,parent:Option<ObjectId>)->Result<(),AetherError>{
        self.validate_constraint_state(&self.object_constraints,&self.allocator,Some((child,parent)))
    }
    pub fn add_copy_location_constraint(&mut self,owner:ObjectId)->Result<ConstraintId,AetherError>{self.add_copy_location_constraint_with_target(owner,None)}
    pub fn add_copy_location_constraint_with_target(&mut self,owner:ObjectId,target:Option<ObjectId>)->Result<ConstraintId,AetherError>{
        let current=self.constraints_for(owner)?;if current.len()>=MAX_STACK{return Err(bad("Constraint stack exceeds budget"))}
        let name=unique_name("Copy Location",current,None)?;
        let mut allocator=self.allocator.clone();let id=alloc(&mut allocator)?;
        let target=target.filter(|id|*id!=owner); // actual Blender self target clears
        let mut map=self.object_constraints.clone();map.entry(owner).or_default().push(ObjectConstraintRecord{id,name,mute:false,influence:1.,kind:ObjectConstraintKind::CopyLocation(CopyLocationConfig{target,..Default::default()})});
        self.validate_constraint_state(&map,&allocator,None)?;self.object_constraints=map;self.allocator=allocator;self.bump_revision("add object Copy Location constraint");Ok(id)
    }
    pub fn duplicate_object_constraint(&mut self,owner:ObjectId,id:ConstraintId)->Result<ConstraintId,AetherError>{
        let current=self.constraints_for(owner)?;if current.len()>=MAX_STACK{return Err(bad("Constraint stack exceeds budget"))}
        let index=current.iter().position(|c|c.id==id).ok_or_else(||bad("Missing constraint"))?;
        let mut copy=current[index].clone();copy.name=unique_name(&copy.name,current,None)?;
        let mut allocator=self.allocator.clone();let id=alloc(&mut allocator)?;copy.id=id;
        let mut map=self.object_constraints.clone();map.get_mut(&owner).unwrap().insert(index+1,copy);
        self.validate_constraint_state(&map,&allocator,None)?;self.object_constraints=map;self.allocator=allocator;self.bump_revision("copy object constraint");Ok(id)
    }
    pub fn replace_object_constraint(&mut self,owner:ObjectId,id:ConstraintId,mut replacement:ObjectConstraintRecord)->Result<ConstraintEditOutcome,AetherError>{
        let current=self.constraints_for(owner)?;let index=current.iter().position(|c|c.id==id).ok_or_else(||bad("Missing constraint"))?;
        if replacement.id!=id||std::mem::discriminant(&replacement.kind)!=std::mem::discriminant(&current[index].kind)||!replacement.influence.is_finite(){return Err(bad("Invalid replacement constraint identity/type/influence"))}
        replacement.name=unique_name(&replacement.name,current,Some(id))?;
        replacement.influence=(replacement.influence.clamp(0.,1.) as f32) as f64;
        let target_applied=replacement.target()!=Some(owner);if !target_applied{replacement.clear_target();}
        let changed=current[index]!=replacement;
        if changed{let mut map=self.object_constraints.clone();map.get_mut(&owner).unwrap()[index]=replacement.clone();self.validate_constraint_state(&map,&self.allocator,None)?;self.object_constraints=map;self.bump_revision("edit object constraint");}
        else{self.validate_object_constraints()?;}
        Ok(ConstraintEditOutcome{changed,target_applied,record:replacement})
    }
    pub fn move_object_constraint(&mut self,owner:ObjectId,id:ConstraintId,to_index:usize)->Result<bool,AetherError>{
        let current=self.constraints_for(owner)?;let from=current.iter().position(|c|c.id==id).ok_or_else(||bad("Missing constraint"))?;
        // BLI move_to_index is unchanged for out-of-range/same index; not a clamp.
        if from==to_index||to_index>=current.len(){return Ok(false)}
        let mut map=self.object_constraints.clone();let stack=map.get_mut(&owner).unwrap();let value=stack.remove(from);stack.insert(to_index,value);
        self.validate_constraint_state(&map,&self.allocator,None)?;self.object_constraints=map;self.bump_revision("reorder object constraints");Ok(true)
    }
    pub fn remove_object_constraint(&mut self,owner:ObjectId,id:ConstraintId)->Result<ObjectConstraintRecord,AetherError>{
        let current=self.constraints_for(owner)?;let index=current.iter().position(|c|c.id==id).ok_or_else(||bad("Missing constraint"))?;
        let mut map=self.object_constraints.clone();let stack=map.get_mut(&owner).unwrap();let value=stack.remove(index);if stack.is_empty(){map.remove(&owner);}
        self.validate_constraint_state(&map,&self.allocator,None)?;self.object_constraints=map;self.bump_revision("remove object constraint");Ok(value)
    }
    /// Call after actual object removal, idempotent and conservative; live IDs
    /// passed accidentally are ignored. Caller owns revision and deletion policy.
    pub fn unlink_deleted_object_constraints(&mut self,deleted:&BTreeSet<ObjectId>){
        let deleted:BTreeSet<_>=deleted.iter().filter(|&&id|!self.objects.contains_key(&id)).copied().collect();
        self.object_constraints.retain(|id,stack|{
            if deleted.contains(id){return false}
            for c in stack.iter_mut(){if c.target().is_some_and(|id|deleted.contains(&id)){c.clear_target();}}
            !stack.is_empty()
        });
    }
    /// Conservative guard for raw-space edits that cannot yet solve the
    /// authored constraint graph. Explicit evaluated helpers below are reads.
    pub fn has_effective_object_constraints_in_ancestry(&self,id:ObjectId)->Result<bool,AetherError>{
        let mut seen=BTreeSet::new();let mut current=Some(id);
        while let Some(id)=current{
            if !seen.insert(id){return Err(bad("Parenting cycle"))}
            if self.constraints_for(id)?.iter().any(ObjectConstraintRecord::is_effective){return Ok(true)}
            current=self.objects.get(&id).ok_or_else(||bad("Missing object"))?.parent;
        }
        Ok(false)
    }
    /// Canonical authored constraints with default FrameOptions. Explicit
    /// animated/deformation document context belongs to FrameRuntime.
    pub fn evaluated_object_world_matrix(&self,id:ObjectId)->Result<Mat4,AetherError>{
        if !self.objects.contains_key(&id){return Err(bad("Missing object"))}
        if self.object_constraints.is_empty(){return self.object_world_matrix(id)}
        let mut rt=FrameRuntime::default();rt.evaluate_demand(self,&FrameOptions::default(),&FrameDemand::default(),1)?;
        rt.matrix(id).ok_or_else(||bad("Missing evaluated object matrix"))
    }
    pub fn evaluated_object_world_mesh(&self,id:ObjectId)->Result<(Mesh,Vec<String>),AetherError>{
        let m=self.evaluated_object_world_matrix(id)?;let (mesh,notes)=self.objects[&id].evaluate_local_mesh();Ok((crate::world_from_owned(mesh,m),notes))
    }
}
