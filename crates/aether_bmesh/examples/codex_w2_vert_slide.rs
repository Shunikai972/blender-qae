#![forbid(unsafe_code)]
use aether_geometry::Mesh;
use aether_bmesh::modal_w2::{transform_vertex_slide,VertSlideOptions};
use std::collections::BTreeMap;
fn main(){
 let mut first=true;print!("{{");
 for(name,factor,even,flipped,clamp,multi)in [
 ("quarter",0.25,false,false,true,false),("negative",-0.3,false,false,true,false),("unclamped_negative",-0.3,false,false,false,false),("clamped_over",1.5,false,false,true,false),("even",0.4,true,false,true,false),("even_flipped",0.4,true,true,true,false),
 ("multi_even",0.4,true,false,true,true),("multi_flip",0.4,true,true,true,true),("multi_proportion",0.4,false,false,true,true)]{
    let mut m=Mesh::new("source",vec![[0.,0.,0.],[2.,0.,0.]],vec![]);m.edges=vec![[0,1]];
    let mut rails=BTreeMap::from([(0,1)]);if multi{m.vertices.extend([[0.,0.,0.],[0.,4.,0.]]);m.edges.push([2,3]);rails.insert(2,3);}
    let opt=VertSlideOptions{factor,even,flipped,clamp,active_vertex:0};let r=transform_vertex_slide(&m,&rails,opt).unwrap();
    if !first{print!(",")}first=false;print!("\"{name}\":{:?}",r.vertices);
 }println!("}}");
}
