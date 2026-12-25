#![forbid(unsafe_code)]
use aether_geometry::Mesh;
use aether_sculpt::mesh_filters_w2::*;
#[test]fn mesh_filter_respects_axes_mask_hiding_and_iteration(){
 let m=Mesh::create_box("b",[2.;3]);let mut mask=vec![0.;8];mask[0]=1.;let mut hidden=vec![false;8];hidden[1]=true;
 let r=mesh_filter_local(&m,&mask,&hidden,MeshFilter::Scale,0.25,[true,false,true],2).unwrap();
 assert_eq!(r.vertices[0],m.vertices[0]);assert_eq!(r.vertices[1],m.vertices[1]);
 for i in 2..8{assert_eq!(r.vertices[i][0],m.vertices[i][0]*1.5);assert_eq!(r.vertices[i][1],m.vertices[i][1]);assert_eq!(r.vertices[i][2],m.vertices[i][2]*1.5)}
 assert!(mesh_filter_local(&m,&[0.],&[],MeshFilter::Sphere,0.25,[true;3],1).is_err());
}
