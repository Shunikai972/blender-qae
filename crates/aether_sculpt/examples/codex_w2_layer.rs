#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face};
use aether_sculpt::layer_w2::LayerState;
fn main(){
 let src=Mesh::new("source",vec![[-0.05,-0.05,0.],[0.05,-0.05,0.],[-0.05,0.05,0.],[0.05,0.05,0.]],vec![Face{vertices:vec![0,1,3,2],material_index:0,smooth:true}]);
 let mut first=true;print!("{{");
 for(name,steps,persistent,height)in [("one",1,false,0.08),("three",3,false,0.08),("layer_hold_reset",2,true,0.008),("large_persistent_context",2,true,0.08)]{
    let mut state=LayerState::new(&src,&[[0.,0.,1.];4],persistent).unwrap();let mut current=src.clone();let mut hist=vec![];let mut disp=vec![];
    for _ in 0..steps{current=state.dab(&current,&[0.,0.25,0.5,1.],&[1.;4],&[],height,0.25,false,[true;3]).unwrap()}
    hist.push(current.vertices.clone());disp.push(state.displacement().to_vec());
    if persistent{for reset in [false,true]{
     current=state.dab(&current,&[0.,0.25,0.5,1.],&[1.;4],&[],height,0.25,reset,[true;3]).unwrap();
     hist.push(current.vertices.clone());disp.push(state.displacement().to_vec());
    }}
    if !first{print!(",")}first=false;print!("\"{name}\":{{\"history\":{:?},\"displacements\":{:?}}}",hist,disp);
 }println!("}}");
}
