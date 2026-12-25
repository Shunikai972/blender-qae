use aether_io::import_glb_scene;
use serde_json::json;
use std::path::Path;
fn convert(p:[f64;3])->[f64;3]{[p[0],-p[2],p[1]]}
fn main(){
 let args:Vec<_>=std::env::args().skip(1).collect();let p=Path::new(&args[0]);
 let scene=match import_glb_scene(&std::fs::read(p).unwrap()){Ok(s)=>s,Err(e)=>{println!("{}",json!({"error":e.to_string()}));return;}};
 assert_eq!(scene.objects.len(),1);let m=&scene.objects[0].mesh;
 let p=m.vertices.iter().copied().map(convert).collect::<Vec<_>>();
 let k=match m.shape_keys.iter().find(|k|k.name=="Flex"){Some(k)=>k,None=>{println!("{}",json!({"error":"missing morph"}));return;}};
 let d=k.offsets.iter().copied().map(convert).collect::<Vec<_>>();
 let faces=m.faces.iter().enumerate().map(|(i,f)|{
    let l=m.uv_layers.iter().map(|u|u.face_corner_uvs[i].iter().zip(&f.vertices).map(|(uv,&j)|json!([[uv[0],1.-uv[1]],p[j as usize]])).collect::<Vec<_>>()).collect::<Vec<_>>();
    json!({"material":m.material_slots.get(f.material_index as usize),"layers":l})
 }).collect::<Vec<_>>();
 println!("{}",json!({"positions":p,"shapes":d,"faces":faces,"weight":k.value,"layers":m.uv_layers.iter().map(|u|&u.name).collect::<Vec<_>>()}));
}
