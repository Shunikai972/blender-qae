//! Explicit local-axis mesh filters of Blender 5.2 sculpt_filter_mesh.cc.
//! Mesh backend; no gesture-derived event history, automasking or texture evaluation.
use aether_geometry::{Mesh,build_edge_to_faces};
use aether_math::Vec3;
use std::collections::BTreeSet;
#[derive(Clone,Copy,Debug)]pub enum MeshFilter{Scale,Inflate,Sphere,Smooth}
pub fn mesh_filter_local(mesh:&Mesh,mask:&[f32],hidden:&[bool],kind:MeshFilter,strength:f64,axes:[bool;3],iterations:usize)->Result<Mesh,String>{
    let n=mesh.vertices.len();
    if mask.len()!=n||mask.iter().any(|w|!w.is_finite()||*w<0.||*w>1.)||(!hidden.is_empty()&&hidden.len()!=n)||
      !strength.is_finite()||strength.abs()>10.||iterations==0||iterations>1000||mesh.faces.iter().any(|f|f.vertices.len()<3||f.vertices.iter().any(|&v|v as usize>=n))||
      n.checked_mul(iterations).is_none_or(|x|x>80_000_000)||mesh.vertices.iter().flatten().any(|v|!v.is_finite()){return Err("mesh filter context or budget invalid".into())}
    let mut m=mesh.clone();m.recompute_normals();let mut normals=vec![Vec3::ZERO;n];let original:Vec<_>=m.vertices.iter().copied().map(Vec3::from_array).collect();
    for(fi,f)in m.faces.iter().enumerate(){let normal=Vec3::from_array(m.face_normals[fi]);let v=&f.vertices;let k=v.len();
        for j in 0..k{let i=v[j]as usize;let p=original[i];let a=(original[v[(j+k-1)%k]as usize]-p).normalize();let b=(original[v[(j+1)%k]as usize]-p).normalize();
            let angle=a.dot(b).clamp(-1.,1.).acos();normals[i]=normals[i]+normal*angle;}}
    for q in &mut normals{*q=q.normalize()}
    let mut adjacent=vec![BTreeSet::new();n];let mut boundary=vec![BTreeSet::new();n];
    let edge_faces=build_edge_to_faces(&m);
    for(&[a,b],list) in &edge_faces{adjacent[a as usize].insert(b as usize);adjacent[b as usize].insert(a as usize);if list.len()==1{boundary[a as usize].insert(b as usize);boundary[b as usize].insert(a as usize);}}
    let mut current=original.clone();
    for _ in 0..iterations{
        let mut next=current.clone();
        for i in 0..n{if hidden.get(i)==Some(&true){continue}
            let factor=strength*(1.-mask[i]as f64);let p=current[i];let delta=match kind{
                MeshFilter::Scale=>original[i]*factor,
                MeshFilter::Inflate=>normals[i]*factor,
                MeshFilter::Sphere=>(p.normalize()-p)*(0.5*factor.abs()),
                MeshFilter::Smooth=>{
                    // Sculpt boundary rule: use only connected boundary neighbors,
                    // preserving endpoints/corners with insufficient interior support.
                    let ring=if boundary[i].is_empty(){&adjacent[i]}else{&boundary[i]};
                    if ring.is_empty() || (!boundary[i].is_empty()&&adjacent[i].len()<=2){Vec3::ZERO}else{
                        let avg=ring.iter().fold(Vec3::ZERO,|s,&j|s+current[j])/ring.len()as f64;(avg-p)*factor.clamp(-1.,1.)
                    }
                }
            };
            let mut d=delta.to_array();for j in 0..3{if !axes[j]{d[j]=0.}}
            next[i]=p+Vec3::from_array(d);
        }
        current=next;
    }
    m.vertices=current.into_iter().map(Vec3::to_array).collect();m.analytical_source=None;m.recompute_normals();Ok(m)
}
