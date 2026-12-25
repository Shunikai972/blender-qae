//! Fail-closed MCP wrappers for A1's bounded checked solid Boolean kernel.
use crate::AetherEngine;
use aether_core::AetherError;
use aether_geometry::Mesh;
use aether_modifiers::{BooleanOp,advanced::apply_boolean_csg_checked};

fn err(s:impl Into<String>)->AetherError{AetherError::InvalidInput(s.into())}
pub fn operation(s:&str)->Result<BooleanOp,AetherError>{
    match s {
        "UNION"=>Ok(BooleanOp::Union),"DIFFERENCE"=>Ok(BooleanOp::Difference),
        "INTERSECT"|"INTERSECTION"=>Ok(BooleanOp::Intersection),
        _=>Err(err("Invalid Boolean operation enum")),
    }
}
/// Return world-space Boolean result using evaluated scene relationships, without mutating either input.
pub fn world(e:&AetherEngine,a:&str,b:&str,op:BooleanOp)->Result<(Mesh,String),AetherError>{
    let aa=e.scene.find_by_name(a).ok_or_else(||AetherError::NotFound(a.into()))?;
    let bb=e.scene.find_by_name(b).ok_or_else(||AetherError::NotFound(b.into()))?;
    if aa.id==bb.id{return Err(err("Boolean inputs must be distinct objects"))}
    if e.scene.objects.values().filter(|o|o.name==a).count()!=1||e.scene.objects.values().filter(|o|o.name==b).count()!=1{
        return Err(err("Ambiguous Boolean object names"))
    }
    let ma=e.scene.evaluate_object_world_mesh(aa.id)?.0;
    let mb=e.scene.evaluate_object_world_mesh(bb.id)?.0;
    apply_boolean_csg_checked(&ma,&mb,op).map_err(err)
}
/// Mutating source mesh only: preserve transform/parent, reject a target modifier
/// stack or shared mesh rather than double-applying evaluated modifiers or
/// corrupting linked data. No mutation before checked kernel succeeds.
pub fn local_replacement(e:&AetherEngine,a:&str,b:&str,op:BooleanOp)->Result<(Mesh,String),AetherError>{
    let obj=e.scene.find_by_name(a).ok_or_else(||AetherError::NotFound(a.into()))?;
    if !obj.modifiers.is_empty(){return Err(err("Apply/remove target modifiers explicitly before source Boolean"))}
    if e.scene.objects.values().filter(|o|o.mesh_id==obj.mesh_id).count()!=1{
        return Err(err("Shared Boolean source mesh requires explicit single-user context"))
    }
    let world_to_local=e.scene.object_world_matrix(obj.id)?.inverse_affine().ok_or_else(||err("Singular Boolean target transform"))?;
    let (mesh,note)=world(e,a,b,op)?;
    let local=mesh.transformed(world_to_local);
    if local.vertices.iter().flatten().any(|v|!v.is_finite()){return Err(err("Invalid local Boolean result"))}
    Ok((local,note))
}

