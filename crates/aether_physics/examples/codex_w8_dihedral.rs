use aether_physics::{ClothSimulation,dihedral::{dihedral_constraints,signed_dihedral_gradients},xpbd::ClothStepSettings};
use aether_geometry::{Mesh,Face};
use serde_json::json;
use std::collections::BTreeMap;
fn main()->Result<(),Box<dyn std::error::Error>>{
 let fps=24f64;let mass=0.3f64;let damping=0.5f64;let mut output=BTreeMap::new();
 for (name,k) in [("0.1",0.1_f64),("10.0",10.)]{
  let mesh=Mesh::new("hinge",vec![[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[0.,-1.,0.]],vec![Face{vertices:vec![0,1,2],smooth:false,material_index:0},Face{vertices:vec![1,0,3],smooth:false,material_index:0}]);
  // Source-derived mapping for this unit-height triangular hinge:
  // Blender sim uses frames, gravity .001, angular stiffness * edge * .1,
  // divided across 3 face vertices. One free vertex means angle damping
  // (average 3 v, force /3) coefficient .5/9 in internal time.
  let edge_avg=(3.+2.*2f64.sqrt())/5.;
  let bends=dihedral_constraints(&mesh,3./(k*0.1*fps*fps))?;
  assert_eq!(bends.len(),1);
  let mut c=ClothSimulation::from_mesh(mesh,[0,1,2],edge_avg/(50.*fps*fps));
  c.gravity=[0.,0.,-9.81*0.001*fps*fps];c.damping=(-damping*fps/9./mass/fps).exp();c.ground_z=None;
  let mut frames=vec![json!({"frame":1,"theta":0.0,"position":c.mesh.vertices[3],"pin_drift":0.0,"degenerate":0})];
  for frame in 2..=40{
   let r=c.step_xpbd_with_dihedral(ClothStepSettings{dt:1./fps,substeps:12,iterations:12,..Default::default()},1./fps,&[1./mass;4],&[],None,&bends)?;
   let p=[0,1,2,3].map(|i|c.mesh.vertices[i]);let theta=signed_dihedral_gradients(p).unwrap().0;
   let pins=[[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]];let drift=(0..3).map(|i|(0..3).map(|j|(p[i][j]-pins[i][j]).powi(2)).sum::<f64>().sqrt()).fold(0.,f64::max);
   frames.push(json!({"frame":frame,"theta":theta,"position":p[3],"pin_drift":drift,"degenerate":r.degenerate_hinge_visits}));
  }
  output.insert(name,frames);
 }
 println!("{}",json!(output));Ok(())
}
