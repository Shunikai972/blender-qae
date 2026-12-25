#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face,QuadOptions,quad_remesh::quad_remesh_orientation_candidate};
use serde::Deserialize;use serde_json::json;
#[derive(Deserialize)]struct Case{p:Vec<[f64;3]>,f:Vec<Vec<u32>>,target:usize}
fn main()->Result<(),Box<dyn std::error::Error>>{
 let data:std::collections::BTreeMap<String,Case>=serde_json::from_slice(&std::fs::read(std::env::args().nth(1).ok_or("input")?)?)?;let mut out=json!({});
 for(k,c)in data{let m=Mesh::new(&k,c.p,c.f.into_iter().map(|vertices|Face{vertices,material_index:0,smooth:true}).collect());let t=std::time::Instant::now();
 out[k]=match quad_remesh_orientation_candidate(&m,QuadOptions{target_faces:c.target,..Default::default()}){Ok(r)=>json!({"p":r.vertices,"f":r.faces.iter().map(|f|&f.vertices).collect::<Vec<_>>(),"seconds":t.elapsed().as_secs_f64()}),Err(e)=>json!({"error":e.to_string(),"seconds":t.elapsed().as_secs_f64()})};}
 println!("{}",out);Ok(())
}