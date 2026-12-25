#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face};
use aether_sculpt::{rotate_w2::*,topology_slide_w2::*};
use std::f64::consts::PI;
fn plane()->Mesh{Mesh::new("plane",vec![[-1.,-1.,0.],[1.,-1.,0.],[1.,1.,0.],[-1.,1.,0.]],vec![Face{vertices:vec![0,1,2,3],material_index:0,smooth:true}])}
#[test]fn dial_wrap_and_rotate_mask_lock(){
 let m=plane();let path=[[0.,0.],[20.,0.],[0.,20.],[-20.,1.],[-20.,-1.],[0.,-20.],[20.,0.],[0.,20.]];
 let angle=dial_rotation(&path,5.).unwrap();assert!((angle-2.5*PI).abs()<1e-12);
 let p=RotateDab{center:[0.;3],axis:[0.,0.,1.],radius:5.,angle:PI/2.,bstrength:1.,falloff:None,hardness:0.,axes:[true;3]};
 let r=rotate_dab(&m,&[0.,1.,0.,0.],&[false,false,true,false],p).unwrap();
 assert!((r.vertices[0][0]-1.).abs()<1e-12);assert!((r.vertices[0][1]+1.).abs()<1e-12);
 assert_eq!(r.vertices[1],m.vertices[1]);assert_eq!(r.vertices[2],m.vertices[2]);assert_eq!(r.faces[0].vertices,m.faces[0].vertices);
}
#[test]fn topology_slide_moves_along_connected_neighbors(){
 let m=plane();let mut p=TopologySlideDab{center:[0.5,0.,0.],last_center:[0.;3],radius:10.,bstrength:0.25,mode:TopologySlideMode::Drag,first_step:true,falloff:None,hardness:0.,axes:[true;3]};
 assert_eq!(topology_slide_dab(&m,&m,&[0.;4],&[],&[],p).unwrap().vertices,m.vertices);
 p.first_step=false;let r=topology_slide_dab(&m,&m,&[0.,0.,0.,0.5],&[],&[],p).unwrap();
 assert_eq!(r.vertices[0],[-0.5,-1.,0.]);assert_eq!(r.vertices[1],m.vertices[1]);assert_eq!(r.vertices[3],[-0.75,1.,0.]);
 let h=topology_slide_dab(&m,&m,&[0.;4],&[],&[true],p).unwrap();assert_eq!(h.vertices,m.vertices);
}
