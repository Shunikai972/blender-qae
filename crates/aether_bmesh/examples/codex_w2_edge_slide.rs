#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face};
use aether_bmesh::modal_w2::{edge_slide,EdgeSlideOptions};
use std::collections::BTreeMap;
fn main(){let mut p=vec![];for y in [0.,1.,2.]{for x in [0.,1.,3.]{p.push([x,y,0.])}}
 let mut f=vec![];for y in 0..2{for x in 0..2{let i=y*3+x;f.push(Face{vertices:vec![i,i+1,i+4,i+3],smooth:false,material_index:0})}}
 let m=Mesh::new("grid",p,f);let rails=BTreeMap::from([(1,[Some(2),Some(0)]),(4,[Some(5),Some(3)]),(7,[Some(8),Some(6)])]);
 let mut first=true;print!("{{");for (name,value,even,flip)in [("proportional_positive",0.25,false,false),("proportional_negative",-0.5,false,false),("even_positive",0.25,true,false),("even_flipped",0.25,true,true)]{
  let r=edge_slide(&m,&rails,EdgeSlideOptions{factor:value,even,flipped:flip,clamp:true,active_vertex:7,unclamped_side:0}).unwrap();
  if !first{print!(",")}first=false;print!("\"{name}\":{:?}",r.vertices);
 }println!("}}");
}