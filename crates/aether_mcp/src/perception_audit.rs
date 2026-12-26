use aether_core::AetherError;
use aether_geometry::{diagnostics,diagnostics_topology,diagnostics_uv,diagnostics_shape_quality,Face,Mesh,TopologyGraph,UvLayer};
use serde::Deserialize;
use serde_json::{json,Value};
#[derive(Deserialize)]
struct Input {snapshot_id:String,object_uid:i64,stage:String,name:String,vertices:Vec<[f64;3]>,edges:Vec<[u32;2]>,faces:Vec<Face>,material_slots:Vec<String>,uv_layers:Vec<UvLayer>,expect_closed:bool,coordinate_space:String,unit_scale_length:f64}
fn invalid(s:impl Into<String>)->AetherError{AetherError::InvalidInput(s.into())}
pub fn analyze(bytes:&[u8],offset:usize,limit:usize,area_epsilon:f64,edge_epsilon:f64)->Result<Value,AetherError>{
    if bytes.len()>256*1024*1024 || !(1..=256).contains(&limit){return Err(invalid("audit budget exceeded"));}
    if !area_epsilon.is_finite()||area_epsilon<0.0||!edge_epsilon.is_finite()||edge_epsilon<0.0{return Err(invalid("invalid epsilon"));}
    let input:Input=serde_json::from_slice(bytes).map_err(|e|invalid(e.to_string()))?;
    if input.coordinate_space!="world"||!input.unit_scale_length.is_finite()||input.unit_scale_length<=0.0{return Err(invalid("invalid coordinates"));}
    if input.vertices.len()>1_000_000||input.edges.len()>2_000_000||input.faces.len()>500_000{return Err(invalid("audit geometry cap"));}
    if input.vertices.iter().flatten().any(|v|!v.is_finite()){return Err(invalid("nonfinite positions; cannot construct native mesh"));}
    let n=input.vertices.len();
    let mut corners=0usize;
    for (i,f) in input.faces.iter().enumerate(){
        corners=corners.checked_add(f.vertices.len()).ok_or_else(||invalid("corner count overflow"))?;
        if corners>4_000_000{return Err(invalid("corner budget exceeded"));}
        if f.vertices.len()<3||f.vertices.iter().any(|&v|v as usize>=n){return Err(invalid(format!("invalid face {i} geometry")));}
    }
    let mut mesh=Mesh::new(&input.name,input.vertices,input.faces);
    mesh.edges=input.edges;mesh.material_slots=input.material_slots;mesh.uv_layers=input.uv_layers;
    let structure=diagnostics::diagnose(&mesh,offset,limit);
    let topology=diagnostics_topology::topology_issues(&mesh,offset,limit,input.expect_closed).map_err(invalid)?;
    let uv=diagnostics_uv::validate_uvs(&mesh,offset,limit);
    let quality=diagnostics_shape_quality::measure_face_quality(&mesh,offset,limit,area_epsilon,edge_epsilon);
    let graph=if structure.total==0{Some(TopologyGraph::from_mesh(&mesh).summary())}else{None};
    let bounds=if mesh.vertices.is_empty(){Value::Null}else{let b=mesh.bounds();json!({"min":b.min.to_array(),"max":b.max.to_array()})};
    Ok(json!({"backend":"blender_official+rust_native_audit","snapshot_id":input.snapshot_id,"object_uid":input.object_uid,
      "stage":input.stage,"coordinate_space":input.coordinate_space,"unit_scale_length":input.unit_scale_length,
      "name":input.name,"bounds":bounds,"vertex_count":mesh.vertices.len(),"face_count":mesh.faces.len(),
      "structure":structure,"topology":topology,"uv":uv,"quality":quality,"graph":graph,
      "expect_closed":input.expect_closed,"coverage":"bounded structural/topological/UV/shape diagnostics; not a universal artistic verdict"}))
}

#[derive(Deserialize)]
struct Pair{a:Input,b:Input}
fn collision_mesh(i:Input)->Result<(Mesh,String,i64,String),AetherError>{
    if i.coordinate_space!="world"||!i.unit_scale_length.is_finite()||i.unit_scale_length<=0.0{return Err(invalid("invalid pair coordinate metadata"));}
    if i.vertices.len()>250_000||i.faces.len()>100_000{return Err(invalid("pair geometry budget exceeded"));}
    if i.vertices.iter().flatten().any(|x|!x.is_finite())||i.faces.iter().any(|f| f.vertices.len()<3||f.vertices.iter().any(|&v|v as usize>=i.vertices.len())){return Err(invalid("malformed pair geometry"));}
    let corners=i.faces.iter().try_fold(0usize,|n,f|n.checked_add(f.vertices.len())).ok_or_else(||invalid("corner overflow"))?;
    if corners>1_000_000{return Err(invalid("pair corner budget exceeded"));}
    let m=Mesh::new(&i.name,i.vertices,i.faces);
    Ok((m,i.snapshot_id,i.object_uid,i.stage))
}
pub fn analyze_pair(bytes:&[u8])->Result<Value,AetherError>{
    if bytes.len()>256*1024*1024{return Err(invalid("pair input budget exceeded"));}
    let pair:Pair=serde_json::from_slice(bytes).map_err(|e|invalid(e.to_string()))?;
    if pair.a.snapshot_id!=pair.b.snapshot_id||pair.a.object_uid==pair.b.object_uid||pair.a.stage!=pair.b.stage||pair.a.unit_scale_length!=pair.b.unit_scale_length{return Err(invalid("pair snapshot mismatch"));}
    let unit=pair.a.unit_scale_length;
    let (a,snapshot,uid_a,stage)=collision_mesh(pair.a)?;let(b,_,uid_b,_)=collision_mesh(pair.b)?;
    if a.faces.is_empty()||b.faces.is_empty(){return Err(invalid("pair requires surface faces"));}
    let ba=aether_geometry::Bvh::from_mesh(&a);let bb=aether_geometry::Bvh::from_mesh(&b);
    let mut intersection=ba.intersections_with(&bb,0.0,32);
    let counts=[intersection.affected_faces_a.len(),intersection.affected_faces_b.len()];
    intersection.affected_faces_a.truncate(256);intersection.affected_faces_b.truncate(256);
    let clearance=ba.clearance_to(&bb);
    Ok(json!({"backend":"blender_official+rust_native_spatial","snapshot_id":snapshot,"stage":stage,"unit_scale_length":unit,
              "coordinate_space":"world","object_a":{"uid":uid_a,"name":a.name},"object_b":{"uid":uid_b,"name":b.name},
              "intersection":intersection,"affected_face_totals":counts,"clearance":clearance,
              "coverage":"surface intersection/clearance; pre-contact samples approximate; no claim about containment without surface crossing"}))
}
