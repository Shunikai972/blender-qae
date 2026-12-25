#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face};
use aether_sculpt::{rotate_w2::*,topology_slide_w2::*};
fn get<T:std::str::FromStr>(it:&mut std::str::SplitWhitespace<'_>)->T{it.next().unwrap().parse().ok().unwrap()}
fn read_mesh(it:&mut std::str::SplitWhitespace<'_>,nv:usize,nf:usize)->Mesh{
    let p=(0..nv).map(|_|std::array::from_fn(|_|get::<f64>(it))).collect();
    let f=(0..nf).map(|_|Face{vertices:(0..get::<usize>(it)).map(|_|get::<u32>(it)).collect(),material_index:0,smooth:true}).collect();Mesh::new("source",p,f)
}
fn main(){
 let data=std::fs::read_to_string(std::env::args().nth(1).unwrap()).unwrap();let mut it=data.split_whitespace();let mut first=true;print!("{{");
 while let Some(name)=it.next(){let mode=it.next().unwrap();let alpha=get::<f64>(&mut it);let nv=get::<usize>(&mut it);let nf=get::<usize>(&mut it);let src=read_mesh(&mut it,nv,nf);let mask:Vec<_>=(0..nv).map(|_|get::<f32>(&mut it)).collect();
  let n=get::<usize>(&mut it);
  let result=if mode=="ROTATE"{
    let events:Vec<[f64;2]>=(0..n).map(|_|std::array::from_fn(|_|get::<f64>(&mut it))).collect();let angle=dial_rotation(&events,5.).unwrap();
    rotate_dab(&src,&mask,&[],RotateDab{center:[0.;3],axis:[0.,0.,1.],radius:5.,angle,bstrength:alpha*alpha,falloff:None,hardness:0.,axes:[true;3]}).unwrap()
  } else{
    let path:Vec<[f64;3]>=(0..n).map(|_|std::array::from_fn(|_|get::<f64>(&mut it))).collect();
    let kind=match mode{"DRAG"=>TopologySlideMode::Drag,"PINCH"=>TopologySlideMode::Pinch,"EXPAND"=>TopologySlideMode::Expand,_=>panic!("invalid mode")};
    let mut m=src.clone();for i in 0..path.len(){let p=TopologySlideDab{center:path[i],last_center:path[i.saturating_sub(1)],radius:5.,bstrength:2.*alpha*alpha,mode:kind,first_step:i==0,hardness:0.,falloff:None,axes:[true;3]};m=topology_slide_dab(&src,&m,&mask,&[],&[],p).unwrap();}
    m
  };
  if !first{print!(",")}first=false;print!("\"{name}\":{:?}",result.vertices);
 }println!("}}");
}
