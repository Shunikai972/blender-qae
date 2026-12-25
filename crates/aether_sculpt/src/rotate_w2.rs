//! Explicit mesh Rotate brush and screen dial. Same geometry is read from the
//! original stroke snapshot rather than compounding absolute rotation steps.
use aether_geometry::Mesh;
use aether_math::Vec3;
use crate::BrushFalloff;

/// Accumulate the signed screen dial rotation, in radians; screen coordinates
/// and threshold use pixels. The initial ray is the first point beyond the
/// threshold. Return the final angle of the gesture, not a frame delta.
pub fn dial_rotation(events:&[[f64;2]], threshold:f64)->Result<f64,String>{
    if events.is_empty() || events.len()>16_384 || !threshold.is_finite() || threshold<0. ||
       events.iter().flatten().any(|x| !x.is_finite()||x.abs()>1e8){return Err("invalid Rotate dial context".into())}
    let origin=events[0];let mut ray=None::<[f64;2]>;let mut previous=0f64;let mut complete=0i32;let mut angle=0f64;
    for p in events.iter().skip(1){
        let dir=[p[0]-origin[0],p[1]-origin[1]];
        let len=dir[0].hypot(dir[1]);
        if len<=threshold{angle=previous;continue}
        let current=[dir[0]/len,dir[1]/len]; let r=*ray.get_or_insert(current);
        let next=(current[0]*r[1]-current[1]*r[0]).atan2(current[0]*r[0]+current[1]*r[1]);
        if next*previous<0. && previous.abs()>std::f64::consts::FRAC_PI_2{
            complete+=if previous<0.{-1}else{1};
        }
        previous=next;angle=next+(complete as f64)*std::f64::consts::TAU;
    }
    Ok(-angle)
}
#[derive(Clone,Copy,Debug)]pub struct RotateDab{
    pub center:[f64;3],pub axis:[f64;3],pub radius:f64,pub angle:f64,pub bstrength:f64,
    pub falloff:Option<BrushFalloff>,pub hardness:f64,pub axes:[bool;3],
}
pub fn rotate_dab(original:&Mesh,mask:&[f32],hidden:&[bool],p:RotateDab)->Result<Mesh,String>{
    if original.vertices.len()>250_000 || original.faces.len()>250_000 ||
       original.vertices.iter().flatten().any(|x|!x.is_finite())||
       original.faces.iter().any(|f|f.vertices.len()<3||f.vertices.iter().any(|&v|v as usize>=original.vertices.len()))||
       mask.len()!=original.vertices.len()||mask.iter().any(|w|!w.is_finite()||*w<0.||*w>1.)||
       (!hidden.is_empty()&&hidden.len()!=original.vertices.len())||
       p.center.iter().chain(&p.axis).any(|x|!x.is_finite())||
       !p.radius.is_finite()||p.radius<=0.||!p.angle.is_finite()||!p.bstrength.is_finite()||p.bstrength<0.||
       !p.hardness.is_finite()||!(0.0..=1.0).contains(&p.hardness){return Err("invalid Rotate brush context".into())}
    let axis=Vec3::from_array(p.axis).try_normalize().ok_or("zero sculpt normal")?;
    let center=Vec3::from_array(p.center);let mut out=original.clone();
    for(i,co)in out.vertices.iter_mut().enumerate(){if hidden.get(i)==Some(&true)||mask[i]>=1.{continue}
        let v=Vec3::from_array(*co)-center;let d=v.length();if d>=p.radius{continue}
        let mut fade=1.-mask[i]as f64;
        if let Some(curve)=p.falloff{let plateau=p.radius*p.hardness;fade*=curve.evaluate(if d<=plateau{0.}else{(d-plateau)/(1.-p.hardness).max(1e-12)},p.radius);}
        let angle=p.angle*p.bstrength*fade;
        let(s,c)=angle.sin_cos();
        let delta=(v*c+axis.cross(v)*s+axis*(axis.dot(v)*(1.-c))-v).to_array();
        for j in 0..3{if p.axes[j]{co[j]+=delta[j]}}
    }
    if out.vertices.iter().flatten().any(|x|!x.is_finite()){return Err("nonfinite Rotate output".into())}
    out.analytical_source=None;out.recompute_normals();Ok(out)
}
