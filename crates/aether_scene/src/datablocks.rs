//! Stable-identity, explicit datablock mutations. Shared source data edits are
//! staged once and propagated to every object referencing that MeshId.
use crate::Scene;
use aether_core::{AetherError,MeshId,ObjectId};
use aether_geometry::Mesh;
use aether_math::Mat4;
use std::collections::BTreeSet;

fn bad(s:impl Into<String>)->AetherError {AetherError::InvalidInput(s.into())}
impl Scene {
    /// Set object-space parent while preserving local basis, not world placement.
    pub fn set_parent(&mut self,child:ObjectId,parent:Option<ObjectId>)->Result<(),AetherError>{
        if !self.objects.contains_key(&child){return Err(bad("Missing child object"))}
        let mut seen=BTreeSet::from([child]);
        let mut current=parent;
        while let Some(p)=current {
            if !seen.insert(p){return Err(bad("Parenting cycle"))}
            current=self.objects.get(&p).ok_or_else(||bad("Missing parent object"))?.parent;
        }
        self.validate_constraints_parent_override(child,parent)?;
        self.objects.get_mut(&child).unwrap().parent=parent;
        self.bump_revision("set object parent");
        Ok(())
    }
    /// Hierarchical world matrix for plain object parenting with identity parent inverse.
    /// For explicit parent inverses, constraints or animated frames use FrameRuntime.
    pub fn object_world_matrix(&self,id:ObjectId)->Result<Mat4,AetherError>{
        let mut seen=BTreeSet::new();
        let mut chain=Vec::new();
        let mut current=Some(id);
        while let Some(id)=current {
            if !seen.insert(id){return Err(bad("Parenting cycle"))}
            let o=self.objects.get(&id).ok_or_else(||bad("Missing object"))?;
            chain.push(o.transform.to_matrix());
            current=o.parent;
        }
        let world=chain.into_iter().rev().fold(Mat4::IDENTITY,|a,b|a.mul_mat(b));
        if world.m.iter().flatten().any(|v|!v.is_finite()){return Err(bad("Invalid world matrix"))}
        Ok(world)
    }
    /// Raw hierarchy mesh evaluation; for authored constraints use `evaluated_object_world_mesh`.
    pub fn evaluate_object_world_mesh(&self,id:ObjectId)->Result<(Mesh,Vec<String>),AetherError>{
        let matrix=self.object_world_matrix(id)?;
        let (local,notes)=self.objects[&id].evaluate_local_mesh();
        Ok((crate::world_from_owned(local,matrix),notes))
    }
    /// Source datablock user count, model-level (not Blender fake/library users).
    pub fn mesh_users(&self,id:MeshId)->usize {
        self.objects.values().filter(|o|o.mesh_id==id).count()
    }
    /// Duplicate with distinct object identity. Shared source retains MeshId;
    /// otherwise allocates new MeshId as Blender's single-user copy does.
    pub fn duplicate_object(&mut self,id:ObjectId,new_name:&str,linked_data:bool)->Result<ObjectId,AetherError>{
        if new_name.is_empty() || self.find_by_name(new_name).is_some(){return Err(bad("Name already exists or is empty"))}
        let mut dup=self.objects.get(&id).ok_or_else(||bad("Missing source object"))?.clone();
        self.validate_object_constraints()?;
        let mut constraints=self.constraints_for(id)?.to_vec();
        let required=1usize.checked_add(if linked_data{0}else{1}).and_then(|n|n.checked_add(dup.modifiers.len())).and_then(|n|n.checked_add(constraints.len())).ok_or_else(||bad("Duplicate identity count overflow"))?;
        let end=self.allocator.peek_next().checked_add(u64::try_from(required).map_err(|_|bad("Duplicate identity count overflow"))?).ok_or_else(||bad("Duplicate ID allocator exhaustion"))?;
        if self.allocator.peek_next()==0||end==u64::MAX{return Err(bad("Duplicate ID allocator exhaustion"))}
        let new_id=ObjectId(self.allocator.next_raw());
        dup.id=new_id;
        dup.name=new_name.to_string();
        if !linked_data {dup.mesh_id=MeshId(self.allocator.next_raw());}
        // Modifier entries are owned by the object.
        for m in &mut dup.modifiers {m.id=aether_core::ModifierId(self.allocator.next_raw());}
        for c in &mut constraints {c.id=aether_core::ConstraintId(self.allocator.next_raw());}
        self.memory.geometry_refs.insert(new_name.to_string(),format!("aether://mesh/{}/revision/{}",dup.mesh_id.0,self.revision.0+1));
        self.objects.insert(new_id,dup);
        if !constraints.is_empty(){self.object_constraints.insert(new_id,constraints);}
        self.bump_revision(format!("duplicate object {new_name}"));
        Ok(new_id)
    }
    /// Apply a fallible pure mesh edit to all data users after validation; if validation
    /// or edit fails, not one user's data or scene revision changes.
    pub fn edit_shared_mesh<F>(&mut self,id:MeshId,edit:F)->Result<usize,AetherError>
    where F:FnOnce(&mut Mesh)->Result<(),AetherError> {
        let users:Vec<_>=self.objects.values().filter(|o|o.mesh_id==id).collect();
        let first=users.first().ok_or_else(||bad("No mesh users"))?;
        let original=serde_json::to_vec(&first.source_mesh).map_err(|e|bad(e.to_string()))?;
        for user in &users {
            if serde_json::to_vec(&user.source_mesh).map_err(|e|bad(e.to_string()))?!=original {
                return Err(bad("Conflicting copies of shared mesh datablock"))
            }
        }
        let mut next=first.source_mesh.clone();
        edit(&mut next)?;
        if next.vertices.iter().flatten().any(|v|!v.is_finite()) ||
            next.faces.iter().flat_map(|f|&f.vertices).any(|&v|v as usize>=next.vertices.len()) ||
            next.edges.iter().flatten().any(|&v|v as usize>=next.vertices.len()) {
            return Err(bad("Invalid edited mesh"))
        }
        let ids:Vec<_>=users.into_iter().map(|o|o.id).collect();
        for oid in &ids {
            self.objects.get_mut(oid).unwrap().source_mesh=next.clone();
            if let Some(sel)=self.edit_selections.get_mut(oid){sel.prune_to_mesh(&next);}
        }
        self.bump_revision(format!("edit shared mesh {}",id.0));
        Ok(ids.len())
    }
    /// Detach the editable mesh before a per-object edit. Preserve geometry.
    pub fn make_mesh_single_user(&mut self,id:ObjectId)->Result<MeshId,AetherError>{
        let mesh_id=self.objects.get(&id).ok_or_else(||bad("Missing object"))?.mesh_id;
        if self.mesh_users(mesh_id)==1{return Ok(mesh_id)}
        let next=MeshId(self.allocator.next_raw());
        let obj=self.objects.get_mut(&id).unwrap();
        obj.mesh_id=next;
        self.memory.geometry_refs.insert(obj.name.clone(),format!("aether://mesh/{}/revision/{}",next.0,self.revision.0+1));
        self.bump_revision("make mesh single user");
        Ok(next)
    }
    /// Refuse dangling hierarchy; explicit caller can unparent children before removal.
    /// Drop editing/semantic links to dead objects atomically.
    pub fn remove_object_checked(&mut self,id:ObjectId)->Result<(),AetherError>{
        if self.objects.values().any(|o|o.parent==Some(id)){return Err(bad("Object has children"))}
        let obj=self.objects.remove(&id).ok_or_else(||bad("Missing object"))?;
        self.unlink_deleted_object_constraints(&BTreeSet::from([id]));
        self.edit_selections.remove(&id);
        self.semantics.roles.remove(&id);
        self.semantics.relations.retain(|r|r.from!=id&&r.to!=id);
        self.memory.geometry_refs.remove(&obj.name);
        self.bump_revision(format!("remove object {}",obj.name));
        Ok(())
    }
}
