//! Explicit Scene Project brush stage, from scene_project.cc.
//! Targets must be evaluated/transformed into the active mesh coordinate space.
use aether_geometry::{Mesh,Bvh};
use aether_math::{Vec3,Ray};
use crate::BrushFalloff;
#[derive(Clone,Copy,Debug)]pub struct SceneProjectDab{pub center:[f64;3],pub radius:f64,pub direction:[f64;3],pub bstrength:f64,pub bidirectional:bool,pub minimum_distance:f64,pub falloff:Option<BrushFalloff>,pub hardness:f64,pub axes:[bool;3]}
pub fn scene_project_dab(mesh:&Mesh,targets:&[Mesh],mask:&[f32],hidden:&[bool],p:SceneProjectDab)->Result<(Mesh,usize),String>{
    let check=|m:&Mesh|!m.vertices.iter().flatten().any(|v|!v.is_finite())&&!m.faces.iter().any(|f|f.vertices.len()<3||f.vertices.iter().any(|&v|v as usize>=m.vertices.len()));
    if !check(mesh)||targets.is_empty()||targets.len()>128||targets.iter().any(|m|!check(m))||
      targets.iter().try_fold(0usize,|s,m|s.checked_add(m.faces.len())).is_none_or(|n|n>250_000)||
      mesh.vertices.len().checked_mul(targets.len()).is_none_or(|n|n>8_000_000)||mask.len()!=mesh.vertices.len()||
      mask.iter().any(|w|!w.is_finite()||*w<0.||*w>1.)||(!hidden.is_empty()&&hidden.len()!=mesh.vertices.len())||
      p.center.iter().any(|x|!x.is_finite())||p.direction.iter().any(|x|!x.is_finite())||!p.radius.is_finite()||p.radius<=0.||
      !p.bstrength.is_finite()||p.bstrength<0.||!p.minimum_distance.is_finite()||!p.hardness.is_finite()||!(0.0..=1.0).contains(&p.hardness){return Err("invalid scene project brush context/budget".into())}
    // Bvh::from_mesh uses a fan tessellation. Exact evaluated triangles or
    // convex planar polygons are required here; don't silently cast to a fan
    // outside a concave or twisted target. Cap the polygon validation work.
    let mut corner_budget=0usize;
    for target in targets {for f in &target.faces {
        let n=f.vertices.len();
        if n>128{return Err("scene project target polygon requires triangulation".into())}
        corner_budget=corner_budget.checked_add(n*n).ok_or("scene project target polygon budget")?;
        if corner_budget>8_000_000{return Err("scene project target polygon budget".into())}
        let v:Vec<_>=f.vertices.iter().map(|&i|Vec3::from_array(target.vertices[i as usize])).collect();
        let base=v[0];let scale=v.iter().map(|p|p.distance(base)).fold(0.,f64::max);
        if !scale.is_finite()||scale<=1e-12{return Err("degenerate scene project target polygon".into())}
        let relative:Vec<_>=v.iter().map(|p|(*p-base)/scale).collect();
        let mut area=Vec3::ZERO;
        for i in 1..n-1{area=area+relative[i].cross(relative[i+1]);}
        let normal=area.try_normalize().ok_or("degenerate scene project target area")?;
        if relative.iter().any(|p|p.dot(normal).abs()>1e-7){return Err("nonplanar scene project target requires triangulation".into())}
        for i in 0..n{let e=relative[(i+1)%n]-relative[i];
            if e.length()<=1e-12||relative.iter().any(|p|e.cross(*p-relative[i]).dot(normal)< -1e-9){
                return Err("concave or degenerate scene project target requires triangulation".into())
            }
        }
    }}
    let direction=Vec3::from_array(p.direction).try_normalize().ok_or("zero project direction")?;
    let center=Vec3::from_array(p.center);let trees:Vec<_>=targets.iter().map(Bvh::from_mesh).collect();
    let mut m=mesh.clone();let mut hits=0;
    for(i,co)in m.vertices.iter_mut().enumerate(){if hidden.get(i)==Some(&true)||mask[i]>=1.{continue}
        let origin=Vec3::from_array(*co);let d=origin.distance(center);if d>=p.radius{continue}
        let mut fade=1.-mask[i]as f64;
        if let Some(curve)=p.falloff{let plateau=p.radius*p.hardness;let dist=if d<=plateau{0.}else{(d-plateau)/(1.-p.hardness).max(1e-12)};
            fade*=curve.evaluate(dist,p.radius)}
        if fade<=0.{continue}
        let mut closest=None::<f64>;
        for tree in &trees{
            for sign in [1.,-1.].into_iter().take(if p.bidirectional{2}else{1}){
                if let Some(hit)=tree.raycast(Ray{origin,direction:direction*sign}){let t=hit.distance*sign;
                    if closest.is_none_or(|z|t.abs()<=z.abs()){closest=Some(t)}
                }
            }
        }
        if let Some(t)=closest{let mut offset=(direction*((t-p.minimum_distance)*p.bstrength*fade)).to_array();
            for k in 0..3{if !p.axes[k]{offset[k]=0.}co[k]+=offset[k]}
            hits+=1;
        }
    }
    if m.vertices.iter().flatten().any(|v|!v.is_finite()){return Err("nonfinite scene project output".into())}
    m.analytical_source=None;m.recompute_normals();Ok((m,hits))
}
