#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face};
use aether_sculpt::mask_filters_w2::*;
#[test]fn masks_are_jacobi_and_hidden_are_immutable(){
 let m=Mesh::new("p",vec![[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]],vec![Face{vertices:vec![0,1,2],smooth:false,material_index:0}]);
 let v=[1.,0.,0.5];let x=filter_mesh_mask(&m,&v,&[true,false,false],&[],MaskFilter::Smooth,1,false).unwrap();
 assert_eq!(x,[1.,0.375,0.5]);assert_eq!(filter_mesh_mask(&m,&v,&[],&[],MaskFilter::Grow,1,false).unwrap(),[1.;3]);
 assert!(filter_mesh_mask(&m,&v,&[true],&[],MaskFilter::Shrink,1,false).is_err());assert!(filter_mesh_mask(&m,&v,&[],&[],MaskFilter::Grow,0,false).is_err());
}
