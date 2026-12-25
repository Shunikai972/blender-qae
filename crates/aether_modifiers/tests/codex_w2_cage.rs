#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face};
use aether_modifiers::cage_w2::*;
#[test]fn affine_precision_partition_and_stale_topology(){
 let cage=Mesh::create_box("c",[2.;3]);let mesh=Mesh::new("q",vec![[0.13,0.21,0.39],[-0.2,0.12,-0.13],[0.35,0.1,-0.42]],vec![Face{vertices:vec![0,1,2],material_index:0,smooth:true}]);
 let b=bind_affine_cage(&mesh,&cage,2.).unwrap();for w in &b.weights{assert!((w.iter().sum::<f64>()-1.).abs()<1e-10);assert!(w.iter().all(|w|*w>=0.));}
 let f=|p:[f64;3]|[p[0]+2.*p[1]+0.3,p[1]*0.5-p[2]+0.1,p[2]+p[0]*0.2];
 let mut moved=cage.clone();for p in &mut moved.vertices{*p=f(*p)}
 let out=deform_affine_cage(&mesh,&moved,&b,1.).unwrap();for (p,q)in mesh.vertices.iter().zip(&out.vertices){let r=f(*p);for k in 0..3{assert!((q[k]-r[k]).abs()<1e-8);}}
 moved.faces.reverse();assert!(deform_affine_cage(&mesh,&moved,&b,1.).is_err());let mut outside=mesh.clone();outside.vertices[0][0]=3.;assert!(bind_affine_cage(&outside,&cage,2.).is_err());
}
#[test]fn correct_second_triangle_surface_mapping(){
 let target=Mesh::new("surface",vec![[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.]],vec![Face{vertices:vec![0,1,2,3],material_index:0,smooth:true}]);let m=Mesh::new("p",vec![[0.2,0.8,0.15]],vec![]);
 let b=bind_triangle_surface(&m,&target).unwrap();let same=deform_triangle_surface(&m,&target,&b,1.).unwrap();for i in 0..3{assert!((same.vertices[0][i]-m.vertices[0][i]).abs()<1e-10)}
 let mut moved=target.clone();for p in &mut moved.vertices{p[0]+=0.4;p[2]+=0.2}let out=deform_triangle_surface(&m,&moved,&b,1.).unwrap();assert!((out.vertices[0][0]-0.6).abs()<1e-10);assert!((out.vertices[0][2]-0.35).abs()<1e-10);
 moved.faces[0].vertices.swap(0,1);assert!(deform_triangle_surface(&m,&moved,&b,1.).is_err());
}