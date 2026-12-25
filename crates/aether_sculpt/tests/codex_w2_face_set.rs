#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face};
use aether_sculpt::face_sets_w2::*;
#[test]fn paint_threshold_and_visibility_transactional(){
 let m=Mesh::new("tri",vec![[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]],vec![Face{vertices:vec![0,1,2],smooth:true,material_index:0}]);
 let q=FaceSetDab{center:[0.;3],radius:2.,bstrength:0.25,falloff:None,hardness:0.,frontface:None,paint_id:None};
 assert_eq!(draw_face_sets_dab(&m,&[3],&[0.5;3],&[],q).unwrap(),(vec![4],1,4));
 assert_eq!(draw_face_sets_dab(&m,&[3],&[0.9;3],&[],q).unwrap(),(vec![3],0,4));assert_eq!(draw_face_sets_dab(&m,&[3],&[0.;3],&[true],q).unwrap(),(vec![3],0,4));
 assert!(draw_face_sets_dab(&m,&[i32::MAX],&[0.;3],&[],q).is_err());
}
