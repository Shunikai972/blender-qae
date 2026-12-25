#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face};
use aether_modifiers::cage_w2::*;
fn main(){
 let cage=Mesh::create_box("cage",[4.;3]);let mesh=Mesh::new("points",vec![[-0.35,0.2,0.1],[0.8,-0.15,0.4],[0.1,0.7,-0.6]],vec![Face{vertices:vec![0,1,2],smooth:false,material_index:0}]);
 let bind=bind_affine_cage(&mesh,&cage,2.).unwrap();let mut moved=cage.clone();for p in &mut moved.vertices{*p=[1.15*p[0]+0.12*p[1]+0.25,0.91*p[1]+0.13*p[2]-0.45,0.8*p[2]+0.19*p[0]+0.36]}
 let deformation=deform_affine_cage(&mesh,&moved,&bind,1.).unwrap();println!("{{\"meshdeform\":{:?}}}",deformation.vertices);
}