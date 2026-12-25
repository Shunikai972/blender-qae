#![forbid(unsafe_code)]
use aether_geometry::{Face,Mesh};
use aether_sculpt::mask_filters_w2::{filter_mesh_mask,MaskFilter};
fn main(){let mut p=vec![];for y in 0..3{for x in 0..4{p.push([x as f64/3.,y as f64/2.,0.])}}
 let mut f=vec![];for y in 0..2{for x in 0..3{let i=y*4+x;f.push(Face{vertices:vec![i,i+1,i+5,i+4],smooth:false,material_index:0})}}
 let m=Mesh::new("grid",p,f);let mask:Vec<_>=(0..m.vertices.len()).map(|i|((i*7+3)%11)as f32/10.).collect();let mut first=true;
 print!("{{");for (name,mode)in [("SMOOTH",MaskFilter::Smooth),("SHARPEN",MaskFilter::Sharpen),("GROW",MaskFilter::Grow),("SHRINK",MaskFilter::Shrink),("CONTRAST_INCREASE",MaskFilter::ContrastIncrease),("CONTRAST_DECREASE",MaskFilter::ContrastDecrease)]{
  for hidden in [false,true]{let mut hv=vec![false;m.vertices.len()];let mut hf=vec![false;m.faces.len()];hv[0]=hidden;hf[0]=hidden;
   let r=filter_mesh_mask(&m,&mask,&hv,&hf,mode,2,false).unwrap();if !first{print!(",")}first=false;print!("\"{}{}\":{:?}",name,if hidden{"_hidden"}else{""},r);
  }
 }println!("}}");
}