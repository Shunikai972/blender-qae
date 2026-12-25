#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face,TopologyGraph};
use aether_modifiers::advanced::{apply_boolean_csg_checked,BooleanOp};
fn load_mesh(it:&mut std::str::SplitWhitespace<'_>)->Mesh{
 let num:usize=it.next().unwrap().parse().unwrap();let nf:usize=it.next().unwrap().parse().unwrap();
 let p=(0..num).map(|_|std::array::from_fn(|_|it.next().unwrap().parse::<f64>().unwrap())).collect();
 let f=(0..nf).map(|_|{let n:usize=it.next().unwrap().parse().unwrap();Face{vertices:(0..n).map(|_|it.next().unwrap().parse::<u32>().unwrap()).collect(),material_index:0,smooth:false}}).collect();
 Mesh::new("fixture",p,f)
}
fn main(){
 let input=std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();let mut it=input.split_whitespace();
 print!("{{");let mut first=true;
 while let Some(case)=it.next(){let a=load_mesh(&mut it);let b=load_mesh(&mut it);
 for(op,name)in [(BooleanOp::Union,"UNION"),(BooleanOp::Intersection,"INTERSECT"),(BooleanOp::Difference,"DIFFERENCE")]{
  if !first{print!(",")}first=false;print!("\"{case}_{name}\":");
  match apply_boolean_csg_checked(&a,&b,op){Ok((m,_))=>{let g=TopologyGraph::from_mesh(&m);print!("{{\"faces\":{},\"vertices\":{},\"euler\":{},\"boundary\":{},\"non_manifold\":{},\"area\":{},\"volume\":{}}}",m.faces.len(),m.vertices.len(),g.euler_characteristic,g.boundary_edges.len(),g.non_manifold_edges.len(),m.surface_area(),m.signed_volume());},
  Err(e)=>print!("{{\"error\":{:?}}}",e)}
 }}
 println!("}}");
}