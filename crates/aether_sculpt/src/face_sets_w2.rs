//! Explicit mesh Draw Face Sets dab. Full pressure/unit overlap supplied as
//! bstrength, no fabricated viewport raycast or automasking state.
use aether_geometry::Mesh;
use aether_math::Vec3;
use crate::BrushFalloff;
#[derive(Clone,Copy,Debug)]pub struct FaceSetDab{pub center:[f64;3],pub radius:f64,pub bstrength:f64,pub falloff:Option<BrushFalloff>,pub hardness:f64,pub frontface:Option<[f64;3]>,pub paint_id:Option<i32>}
pub fn draw_face_sets_dab(mesh:&Mesh,face_sets:&[i32],mask:&[f32],hide_faces:&[bool],params:FaceSetDab)->Result<(Vec<i32>,usize,i32),String>{
    if face_sets.len()!=mesh.faces.len()||mask.len()!=mesh.vertices.len()||mask.iter().any(|w|!w.is_finite()||*w<0.||*w>1.)||
      (!hide_faces.is_empty()&&hide_faces.len()!=mesh.faces.len())||params.center.iter().any(|v|!v.is_finite())||
      !params.radius.is_finite()||params.radius<=0.||!params.bstrength.is_finite()||params.bstrength<0.||!params.hardness.is_finite()||!(0.0..=1.0).contains(&params.hardness)||
      mesh.faces.iter().any(|f| f.vertices.len()<3||f.vertices.iter().any(|&v|v as usize>=mesh.vertices.len())){return Err("invalid face-set brush context".into())}
    let id=match params.paint_id{Some(i) if i>0=>i,Some(_)=>return Err("invalid paint face set id".into()),None=>face_sets.iter().copied().fold(1,i32::max).checked_add(1).ok_or("face set id exhausted")?};
    let eye=params.frontface.map(|v|Vec3::from_array(v).try_normalize().ok_or("invalid frontface normal")).transpose()?;
    let center=Vec3::from_array(params.center);let mut out=face_sets.to_vec();let mut changed=0;
    for(i,f)in mesh.faces.iter().enumerate(){if hide_faces.get(i)==Some(&true){continue}
        let p:Vec<_>=f.vertices.iter().map(|&v|Vec3::from_array(mesh.vertices[v as usize])).collect();
        let mid=p.iter().copied().fold(Vec3::ZERO,|a,b|a+b)/p.len()as f64;let d=mid.distance(center);if d>=params.radius{continue}
        let mut fade=1.-f.vertices.iter().map(|&v|mask[v as usize]as f64).sum::<f64>()/p.len()as f64;
        if let Some(eye)=eye{let n=(0..p.len()).fold(Vec3::ZERO,|s,j|s+(p[j]-mid).cross(p[(j+1)%p.len()]-mid)).normalize();fade*=eye.dot(n).max(0.);}
        if let Some(curve)=params.falloff{let plateau=params.radius*params.hardness;
            let dist=if d<=plateau{0.}else{(d-plateau)/(1.-params.hardness).max(1e-12)};
            fade*=curve.evaluate(dist,params.radius);}
        if fade*params.bstrength>0.05 && out[i]!=id{out[i]=id;changed+=1}
    }
    Ok((out,changed,id))
}
