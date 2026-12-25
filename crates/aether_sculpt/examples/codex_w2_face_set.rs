#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face};
use aether_sculpt::face_sets_w2::{FaceSetDab,draw_face_sets_dab};
fn main(){
 let m=Mesh::new("plane",vec![[-1.,-1.,0.],[1.,-1.,0.],[1.,1.,0.],[-1.,1.,0.]],vec![Face{vertices:vec![0,1,2,3],material_index:0,smooth:true}]);
 let mut first=true;print!("{{");
 for (name,alpha,mask)in [("regular",1f64,[0.;4]),("fullmask",1.,[1.;4]),("half",0.5,[0.5;4]),("strongmask",0.5,[0.9;4]),("mixed",0.5,[0.,1.,1.,1.])]{let r=draw_face_sets_dab(&m,&[3],&mask,&[],FaceSetDab{center:[0.;3],radius:5.,bstrength:alpha*alpha,falloff:None,hardness:0.,frontface:None,paint_id:None}).unwrap();
  if !first{print!(",")}first=false;print!("\"{name}\":{:?}",r.0);}
 println!("}}");
}