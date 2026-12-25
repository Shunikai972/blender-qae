#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face};
use aether_sculpt::scene_project_w2::*;
fn plane(z:f64)->Mesh{Mesh::new("p",vec![[-1.,-1.,z],[1.,-1.,z],[1.,1.,z],[-1.,1.,z]],vec![Face{vertices:vec![0,1,2,3],material_index:0,smooth:true}])}
#[test]fn nearest_signed_projection_offset_mask_and_miss(){
 let mut src=plane(0.);for p in &mut src.vertices{p[0]*=0.5;p[1]*=0.5;}let targets=[plane(-0.5),plane(0.25)];
 let p=SceneProjectDab{center:[0.;3],radius:5.,direction:[0.,0.,-1.],bstrength:0.5,bidirectional:true,minimum_distance:0.,falloff:None,hardness:0.,axes:[true;3]};
 let (m,h)=scene_project_dab(&src,&targets,&[0.,1.,0.5,0.],&[],p).unwrap();assert_eq!(h,3);assert!((m.vertices[0][2]-0.125).abs()<1e-10);assert_eq!(m.vertices[1][2],0.);assert!((m.vertices[2][2]-0.0625).abs()<1e-10);
 let mut q=p;q.bidirectional=false;q.minimum_distance=0.1;let(m,h)=scene_project_dab(&src,&targets,&[0.;4],&[],q).unwrap();assert_eq!(h,4);assert!((m.vertices[0][2]+0.2).abs()<1e-10);
 let(m,h)=scene_project_dab(&src,&[plane(0.25)],&[0.;4],&[],q).unwrap();assert_eq!(h,0);assert_eq!(m.vertices,src.vertices);
 assert!(scene_project_dab(&src,&[],&[0.;4],&[],p).is_err());
}

#[test]fn ambiguous_target_is_rejected_before_projection(){
 let src=plane(0.);
 let target=Mesh::new("notched",vec![[-2.,-2.,-1.],[2.,-2.,-1.],[0.2,0.,-1.],[2.,2.,-1.],[-2.,2.,-1.]],vec![Face{vertices:vec![0,1,2,3,4],material_index:0,smooth:true}]);
 let p=SceneProjectDab{center:[0.;3],radius:5.,direction:[0.,0.,-1.],bstrength:1.,bidirectional:false,minimum_distance:0.,falloff:None,hardness:0.,axes:[true;3]};
 assert!(scene_project_dab(&src,&[target],&[0.;4],&[],p).is_err());
}
