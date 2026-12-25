use aether_physics::{*,xpbd::ClothStepSettings};
use aether_geometry::{Mesh,Face};
use serde_json::json;
fn main()->Result<(),Box<dyn std::error::Error>>{
 let mut w=RigidBodyWorld{bodies:vec![RigidBody{name:"Ball".into(),position:[0.,0.,3.],velocity:[0.;3],mass:1.,radius:0.5,restitution:0.8,friction:0.}],gravity:[0.,0.,-9.81],ground_z:0.,frame:0};
 let mut rigid=vec![w.bodies[0].position];
 for _ in 2..=40{for _ in 0..8{w.step_continuous(1./192.,&[],32)?;}rigid.push(w.bodies[0].position);}
 let mut vertices=vec![];let mut faces=vec![];
 for y in 0..4{for x in 0..4{vertices.push([x as f64/3.,y as f64/3.,1.5]);}}
 for y in 0..3{for x in 0..3{let i=(y*4+x) as u32;for f in [[i,i+1,i+5],[i,i+5,i+4]]{faces.push(Face{vertices:f.to_vec(),smooth:false,material_index:0})}}}
 let pins=[0,4,8,12];let m=Mesh::new("Patch",vertices,faces);
 let mut c=ClothSimulation::from_mesh(m,pins,1e-5);c.ground_z=None;c.damping=0.99;add_cloth_bending_constraints(&mut c,0.001);
 let mut cloth=vec![c.mesh.vertices.clone()];
 for _ in 2..=20{c.step_xpbd(ClothStepSettings{dt:1./24.,substeps:8,iterations:12,thickness:0.005,..Default::default()},1./24.,&[1.;16],&[],None)?;cloth.push(c.mesh.vertices.clone());}
 println!("{}",json!({"rigid":rigid,"cloth":cloth}));Ok(())
}
