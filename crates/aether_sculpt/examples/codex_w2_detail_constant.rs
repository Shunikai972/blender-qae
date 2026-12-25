#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face};
use aether_sculpt::dyntopo_w2::adaptive_detail_constant;
fn main(){
 let data=std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();let mut it=data.split_whitespace();
 print!("{{");let mut first=true;
 while let Some(name)=it.next(){let resolution:f64=it.next().unwrap().parse().unwrap();let nv:usize=it.next().unwrap().parse().unwrap();let nf:usize=it.next().unwrap().parse().unwrap();
  let vs=(0..nv).map(|_|std::array::from_fn(|_|it.next().unwrap().parse::<f64>().unwrap())).collect();
  let fs=(0..nf).map(|_|{let n:usize=it.next().unwrap().parse().unwrap();Face{vertices:(0..n).map(|_|it.next().unwrap().parse().unwrap()).collect(),material_index:0,smooth:true}}).collect();
  let m=Mesh::new(name,vs,fs);let t=std::time::Instant::now();
  if !first{print!(",")}first=false;print!("\"{name}\":");
  match adaptive_detail_constant(&m,&vec![0.;nv],resolution,1.,12){
   Ok(o)=>print!("{{\"p\":{:?},\"f\":{:?},\"seconds\":{},\"splits\":{},\"collapses\":{}}}",o.mesh.vertices,o.mesh.faces.iter().map(|f|&f.vertices).collect::<Vec<_>>(),t.elapsed().as_secs_f64(),o.splits,o.collapses),
   Err(e)=>print!("{{\"error\":{:?}}}",e)
  }
 }println!("}}");
}