#![forbid(unsafe_code)]
use aether_io::{import_glb_scene,gltf_import::blender_byte_color};
use aether_geometry::AttributeValues;
use aether_math::{Mat4,Vec3};
use serde_json::json;
fn c(p:[f64;3])->[f64;3]{[p[0],-p[2],p[1]]}
fn main(){
 let p=std::env::args().nth(1).unwrap();
 let s=match import_glb_scene(&std::fs::read(p).unwrap()){Ok(s)=>s,Err(e)=>{println!("{}",json!({"error":e.to_string()}));return;}};
 let o=&s.objects[0];let m=&o.mesh;let k=m.shape_keys.iter().find(|k|k.name=="Flex").unwrap();
 let b=Mat4{m:[[1.,0.,0.,0.],[0.,0.,-1.,0.],[0.,1.,0.,0.],[0.,0.,0.,1.]]};
 let bi=Mat4{m:[[1.,0.,0.,0.],[0.,0.,1.,0.],[0.,-1.,0.,0.],[0.,0.,0.,1.]]};
 let world=m.vertices.iter().map(|&p|c(o.world_matrix.transform_point(Vec3::from_array(p)).to_array())).collect::<Vec<_>>();
 let loops=m.faces.iter().flat_map(|f|f.vertices.iter().copied()).collect::<Vec<_>>();
 let norms=loops.iter().map(|&i|c(m.vertex_normals[i as usize])).collect::<Vec<_>>();
 let mut cols=vec![];let mut src=vec![];
 for(name,v)in &m.vertex_colors{
   let color=loops.iter().map(|&i|blender_byte_color(v[i as usize])).collect::<Vec<_>>();
   src.push(json!({"name":name,"colors":v}));
   cols.push(json!({"name":name,"domain":"CORNER","colors":color}));
 }
 let uvs=m.uv_layers.iter().map(|u|u.face_corner_uvs.iter().zip(&m.faces).flat_map(|(p,f)|
 p.iter().zip(&f.vertices).map(|(uv,&i)|json!([[uv[0],1.-uv[1]],i]))).collect::<Vec<_>>()).collect::<Vec<_>>();
 let mut tangent=json!({});for a in &m.custom_attributes{
  if a.name.starts_with("gltf_tangent"){
    tangent[&a.name]=match &a.values{AttributeValues::Vec3(v)=>json!(v),AttributeValues::Float(v)=>json!(v),AttributeValues::Bool(v)=>json!(v),_=>unreachable!()};
  }
 }
 println!("{}",json!({"local":m.vertices.iter().copied().map(c).collect::<Vec<_>>(),"world":world,"matrix":b.mul_mat(o.world_matrix).mul_mat(bi).m,
 "faces":m.faces.iter().map(|f|&f.vertices).collect::<Vec<_>>(),"smooth":m.faces.iter().map(|f|f.smooth).collect::<Vec<_>>(),
 "loop_normals":norms,"loop_indices":loops,"uvs":uvs,"colors":cols,"source_colors":src,"tangent":tangent,
 "morphs":k.offsets.iter().copied().map(c).collect::<Vec<_>>(),"morph_weight":k.value}));
}
