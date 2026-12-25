#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face};
use aether_sculpt::scene_project_w2::{SceneProjectDab,scene_project_dab};
fn load_mesh(it:&mut std::str::SplitWhitespace<'_>)->Mesh{
 let nv:usize=it.next().unwrap().parse().unwrap();let nf:usize=it.next().unwrap().parse().unwrap();
 let p=(0..nv).map(|_|std::array::from_fn(|_|it.next().unwrap().parse::<f64>().unwrap())).collect();
 let f=(0..nf).map(|_|{let n:usize=it.next().unwrap().parse().unwrap();Face{vertices:(0..n).map(|_|it.next().unwrap().parse().unwrap()).collect(),material_index:0,smooth:true}}).collect();Mesh::new("mesh",p,f)
}
fn main(){let data=std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();let mut it=data.split_whitespace();let mut first=true;print!("{{");
 while let Some(name)=it.next(){let alpha:f64=it.next().unwrap().parse().unwrap();let bidir=it.next().unwrap()=="1";let minimum=it.next().unwrap().parse().unwrap();let nt:usize=it.next().unwrap().parse().unwrap();
  let src=load_mesh(&mut it);let mask:Vec<_>=(0..src.vertices.len()).map(|_|it.next().unwrap().parse::<f32>().unwrap()).collect();
  let targets:Vec<_>=(0..nt).map(|_|load_mesh(&mut it)).collect();let r=scene_project_dab(&src,&targets,&mask,&[],SceneProjectDab{center:[0.;3],radius:5.,direction:[0.,0.,-1.],bstrength:alpha*alpha,bidirectional:bidir,minimum_distance:minimum,falloff:None,hardness:0.,axes:[true;3]}).unwrap();
  if !first{print!(",")}first=false;print!("\"{name}\":{{\"vertices\":{:?},\"hits\":{}}}",r.0.vertices,r.1);
 }println!("}}");
}