//! Explicit mesh Topology brush slide stage (DRAG, PINCH, EXPAND).
//! First stroke step is a no-op; subsequent steps use current neighbor
//! positions and original positions for falloff, not arbitrary remeshing.
use aether_geometry::Mesh;
use aether_math::Vec3;
use crate::BrushFalloff;
use std::collections::BTreeSet;
#[derive(Clone,Copy,Debug)]pub enum TopologySlideMode{Drag,Pinch,Expand}
#[derive(Clone,Copy,Debug)]pub struct TopologySlideDab{
    pub center:[f64;3],pub last_center:[f64;3],pub radius:f64,pub bstrength:f64,
    pub mode:TopologySlideMode,pub first_step:bool,pub hardness:f64,
    pub falloff:Option<BrushFalloff>,pub axes:[bool;3],
}
pub fn topology_slide_dab(original:&Mesh,current:&Mesh,mask:&[f32],hidden_vertices:&[bool],hidden_faces:&[bool],p:TopologySlideDab)->Result<Mesh,String>{
    let n=original.vertices.len();
    if n>250_000 || original.faces.len()>250_000||current.vertices.len()!=n||current.faces.len()!=original.faces.len()||
       original.faces.iter().zip(&current.faces).any(|(f,g)|f.vertices!=g.vertices||f.vertices.len()<3||f.vertices.iter().any(|&v|v as usize>=n))||
       original.vertices.iter().chain(&current.vertices).flatten().any(|x|!x.is_finite())||
       mask.len()!=n||mask.iter().any(|w|!w.is_finite()||*w<0.||*w>1.)||
       (!hidden_vertices.is_empty()&&hidden_vertices.len()!=n)||(!hidden_faces.is_empty()&&hidden_faces.len()!=current.faces.len())||
       p.center.iter().chain(&p.last_center).any(|x|!x.is_finite())||!p.radius.is_finite()||p.radius<=0.||
       !p.bstrength.is_finite()||p.bstrength<0.||!p.hardness.is_finite()||!(0.0..=1.0).contains(&p.hardness){return Err("invalid Topology Slide brush context".into())}
    if p.first_step{return Ok(current.clone())}
    let mut neighbors=vec![BTreeSet::new();n];let mut incidence=0usize;
    for(fi,f)in current.faces.iter().enumerate(){if hidden_faces.get(fi)==Some(&true){continue}
        incidence=incidence.checked_add(f.vertices.len()).ok_or("neighbor budget")?;if incidence>2_000_000{return Err("neighbor budget exceeded".into())}
        let m=f.vertices.len();
        for j in 0..m{let a=f.vertices[j]as usize;let b=f.vertices[(j+1)%m]as usize;if a!=b{neighbors[a].insert(b);neighbors[b].insert(a);}}
    }
    let center=Vec3::from_array(p.center);let last=Vec3::from_array(p.last_center);
    let mut out=current.clone();
    for(i,co)in out.vertices.iter_mut().enumerate(){
        if hidden_vertices.get(i)==Some(&true)||mask[i]>=1.{continue}
        let x=Vec3::from_array(*co);let d=Vec3::from_array(original.vertices[i]).distance(center);if d>=p.radius{continue}
        let dir=match p.mode{TopologySlideMode::Drag=>center-last,TopologySlideMode::Pinch=>center-x,TopologySlideMode::Expand=>x-center};
        let Some(dir)=dir.try_normalize()else{continue};let mut fade=1.-mask[i]as f64;
        if let Some(curve)=p.falloff{let plateau=p.radius*p.hardness;fade*=curve.evaluate(if d<=plateau{0.}else{(d-plateau)/(1.-p.hardness).max(1e-12)},p.radius);}
        let mut t=Vec3::ZERO;
        for &j in &neighbors[i]{
            let disp=Vec3::from_array(current.vertices[j])-x;if let Some(e)=disp.try_normalize(){if dir.dot(e)>0.{t=t+e*dir.dot(disp)}}
        }
        let delta=(t*(fade*p.bstrength)).to_array();for j in 0..3{if p.axes[j]{co[j]+=delta[j]}}
    }
    if out.vertices.iter().flatten().any(|x|!x.is_finite()){return Err("nonfinite Topology Slide output".into())}
    out.analytical_source=None;out.recompute_normals();Ok(out)
}
