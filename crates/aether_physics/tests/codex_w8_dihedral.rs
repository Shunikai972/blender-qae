use aether_physics::{ClothSimulation,dihedral::{dihedral_constraints,signed_dihedral_gradients},xpbd::ClothStepSettings};
use aether_geometry::{Mesh,Face};
fn tri(a:[u32;3])->Face{Face{vertices:a.to_vec(),smooth:false,material_index:0}}
fn rest()->Mesh{
 Mesh::new("Hinge",vec![[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[0.,-1.,0.]],vec![tri([0,1,2]),tri([1,0,3])])
}
#[test]
fn signed_angular_constraint_unfolds_and_pins_exactly(){
 let mesh=rest();let bends=dihedral_constraints(&mesh,0.).unwrap();assert_eq!(bends.len(),1);assert_eq!(bends[0].rest_angle,0.);
 let mut c=ClothSimulation::from_mesh(mesh,[0,1,2],0.);
 c.mesh.vertices[3]=[0.,-0.5,0.75f64.sqrt()];c.prev_positions=c.mesh.vertices.clone();c.gravity=[0.;3];c.ground_z=None;c.damping=0.95;
 let angles=|c:&ClothSimulation|signed_dihedral_gradients([0,1,2,3].map(|i|c.mesh.vertices[i])).unwrap().0;
 assert!((angles(&c).abs()-std::f64::consts::PI/3.).abs()<1e-8);
 for _ in 0..10{let r=c.step_xpbd_with_dihedral(ClothStepSettings{dt:1./24.,substeps:4,iterations:12,..Default::default()},1./24.,&[1.;4],&[],None,&bends).unwrap();assert_eq!(r.degenerate_hinge_visits,0);}
 assert!(angles(&c).abs()<1e-5);assert_eq!(&c.mesh.vertices[..3],&[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]]);
 let mut bad=rest();bad.faces[1]=tri([0,1,3]);assert!(dihedral_constraints(&bad,0.).is_err());
}
#[test]
fn positional_self_contact_detects_nonincident_triangle_and_respects_pins(){
 let mesh=Mesh::new("Separate triangles",vec![[-1.,-1.,0.],[1.,-1.,0.],[0.,1.,0.],[0.,0.,0.001],[2.,0.,1.],[2.,1.,1.]],vec![tri([0,1,2]),tri([3,4,5])]);
 let mut c=ClothSimulation::from_mesh(mesh,[0,1,2,4,5],0.);c.constraints.clear();c.gravity=[0.;3];c.damping=1.;c.ground_z=None;
 let mut baseline=c.clone();
 let settings=ClothStepSettings{dt:1./24.,substeps:1,iterations:4,thickness:0.02,self_contact:true,..Default::default()};
 let r=c.step_xpbd(settings,1./24.,&[1.;6],&[],None).unwrap();
 let b=baseline.step_xpbd(ClothStepSettings{self_contact:false,..settings},1./24.,&[1.;6],&[],None).unwrap();
 assert!(r.self_contacts>0);assert_eq!(b.self_contacts,0);assert!((c.mesh.vertices[3][2]-0.02).abs()<1e-8);assert_eq!(baseline.mesh.vertices[3][2],0.001);
 assert_eq!(&c.mesh.vertices[0..3],&baseline.mesh.vertices[0..3]);
}
