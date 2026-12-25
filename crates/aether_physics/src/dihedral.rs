//! Signed dihedral XPBD bending (for oriented triangular manifold cloth).
//! Rest angle and analytic gradients operate in radians, not surrogate opposite
//! vertex distance. Method is explicit XPBD, not Blender's implicit solver.
use aether_core::AetherError;
use aether_geometry::Mesh;
use aether_math::Vec3;
use std::collections::{BTreeMap,BTreeSet};

fn bad(s:&str)->AetherError{AetherError::InvalidInput(format!("Cloth dihedral: {s}"))}
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct DihedralBendConstraint{pub verts:[usize;4],pub rest_angle:f64,pub compliance:f64}
pub(super) fn wrap(x:f64)->f64{x.sin().atan2(x.cos())}
/// Signed angle between consistently oriented adjacent triangles, and its
/// world-space gradients for vertices [edge_a, edge_b, opposite_a, opposite_b].
pub fn signed_dihedral_gradients(p:[[f64;3];4])->Option<(f64,[[f64;3];4])>{
 let [a,b,c,d]=p.map(Vec3::from_array);let e=b-a;let l2=e.dot(e);if l2<=1e-20{return None}let l=l2.sqrt();
 let n1=e.cross(c-a);let n2=(d-a).cross(e);
 let s1=n1.dot(n1);let s2=n2.dot(n2);
 if s1<=1e-24||s2<=1e-24{return None}
 let h1=n1/s1.sqrt();let h2=n2/s2.sqrt();let theta=(e/l).dot(h1.cross(h2)).atan2(h1.dot(h2));
 let g2=n1*(-l/s1);let g3=n2*(-l/s2);
 let g0=g2*(-(b-c).dot(e)/l2)+g3*(-(b-d).dot(e)/l2);
 let g1=g2*(-(c-a).dot(e)/l2)+g3*(-(d-a).dot(e)/l2);
 let grads=[g0,g1,g2,g3].map(Vec3::to_array);
 (theta.is_finite()&&grads.iter().flatten().all(|v|v.is_finite())).then_some((theta,grads))
}
/// Extract two-triangle hinges only; boundary produces no spring, n-gons,
/// repeated vertices, inconsistent winding and nonmanifold edges explicit errors.
pub fn dihedral_constraints(mesh:&Mesh,compliance:f64)->Result<Vec<DihedralBendConstraint>,AetherError>{
 if !compliance.is_finite()||compliance<0.||mesh.vertices.len()>16384||mesh.faces.len()>32768{return Err(bad("compliance or topology budget"))}
 let mut edges=BTreeMap::<(usize,usize),Vec<(usize,usize,usize)>>::new();
 for f in &mesh.faces{
  if f.vertices.len()!=3{return Err(bad("only triangular faces supported"))}
  let a:[usize;3]=std::array::from_fn(|i|f.vertices[i] as usize);
  if a.iter().any(|&v|v>=mesh.vertices.len())||a.iter().collect::<BTreeSet<_>>().len()!=3{return Err(bad("triangle indices"))}
  let p=a.map(|i|Vec3::from_array(mesh.vertices[i]));
  if (p[1]-p[0]).cross(p[2]-p[0]).length()<=1e-12||p.iter().any(|p|p.to_array().iter().any(|v|!v.is_finite())){return Err(bad("degenerate rest triangle"))}
  for i in 0..3{let v=a[i];let w=a[(i+1)%3];edges.entry((v.min(w),v.max(w))).or_default().push((v,w,a[(i+2)%3]));}
 }
 let mut out=vec![];
 for (_,e) in edges{
  if e.len()==1{continue}
  if e.len()!=2||e[0].0!=e[1].1||e[0].1!=e[1].0||e[0].2==e[1].2{return Err(bad("nonmanifold/inconsistent rest hinge"))}
  let verts=[e[0].0,e[0].1,e[0].2,e[1].2];let p=verts.map(|i|mesh.vertices[i]);
  let (angle,_)=signed_dihedral_gradients(p).ok_or_else(||bad("invalid rest angle"))?;
  out.push(DihedralBendConstraint{verts,rest_angle:angle,compliance});
 }
 Ok(out)
}

#[cfg(test)]
mod tests{
 use super::*;
 #[test]
 fn analytic_gradient_matches_finite_difference(){
  for p in [
   [[0.,0.,0.],[1.,0.,0.],[0.2,0.7,0.4],[0.1,-0.5,0.3]],
   [[3.,-4.,2.],[3.25,-3.1,2.4],[2.7,-3.3,1.9],[4.,-3.8,1.3]],
   [[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[0.,-1.,0.]],
  ]{
   let (_,grad)=signed_dihedral_gradients(p).unwrap();
   for i in 0..4{for j in 0..3{let mut p1=p;let mut p2=p;p1[i][j]+=1e-6;p2[i][j]-=1e-6;
    let a=signed_dihedral_gradients(p1).unwrap().0;let b=signed_dihedral_gradients(p2).unwrap().0;
    assert!((wrap(a-b)/2e-6-grad[i][j]).abs()<1e-7);
   }}
   for j in 0..3{assert!(grad.iter().map(|g|g[j]).sum::<f64>().abs()<1e-12);}
  }
 }
}
