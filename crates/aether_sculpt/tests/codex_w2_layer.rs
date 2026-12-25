#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face};
use aether_sculpt::layer_w2::*;
#[test]fn layer_state_accumulates_and_invert_resets_persistent_masked(){
 let m=Mesh::new("plane",vec![[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]],vec![Face{vertices:vec![0,1,2],material_index:0,smooth:true}]);
 let mut s=LayerState::new(&m,&[[0.,0.,1.];3],true).unwrap();
 let mask=[0.,0.5,1.];let mut r=s.dab(&m,&mask,&[1.;3],&[],0.1,0.25,false,[true;3]).unwrap();
 assert!((r.vertices[0][2]-0.02625).abs()<1e-8);assert!((r.vertices[1][2]-0.0065625).abs()<1e-8);
 assert_eq!(r.vertices[2],m.vertices[2]);
 r=s.dab(&r,&mask,&[1.;3],&[],0.1,0.25,false,[true;3]).unwrap();let z=r.vertices[0][2];let before=s.displacement().to_vec();
 assert!(s.dab(&r,&mask,&[],&[],0.1,0.25,false,[true;3]).is_err());assert_eq!(s.displacement(),before);
 let q=s.dab(&r,&mask,&[1.;3],&[],0.1,0.25,true,[true;3]).unwrap();assert!(q.vertices[0][2]<z);
 assert!((s.displacement()[0]-0.34453125).abs()<1e-7);
}
