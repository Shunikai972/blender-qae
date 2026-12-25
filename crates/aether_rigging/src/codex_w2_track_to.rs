//! World-space Track To kernel for finite nonsingular TRS. Blender 5.2 constraint.cc
//! vectomat/trackto_evaluate, and math_matrix_c.cc polar interpolation (TRS no shear case).
use aether_core::AetherError;
use aether_math::{Mat4,Transform,Vec3};
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct TrackAxis{pub axis:usize,pub negative:bool}
fn bad()->AetherError{AetherError::InvalidInput("Invalid Track To axes, scale or transform".into())}
fn col(m:Mat4,i:usize)->Vec3{Vec3::new(m.m[0][i],m.m[1][i],m.m[2][i])}
pub(super) fn quat(m:Mat4)->[f64;4]{
    let a=m.m;let tr=a[0][0]+a[1][1]+a[2][2];
    let q=if tr>0.{
        let s=2.*(tr+1.).sqrt();[s/4.,(a[2][1]-a[1][2])/s,(a[0][2]-a[2][0])/s,(a[1][0]-a[0][1])/s]
    }else if a[0][0]>a[1][1]&&a[0][0]>a[2][2]{
        let s=2.*(1.+a[0][0]-a[1][1]-a[2][2]).max(0.).sqrt();[(a[2][1]-a[1][2])/s,s/4.,(a[0][1]+a[1][0])/s,(a[0][2]+a[2][0])/s]
    }else if a[1][1]>a[2][2]{
        let s=2.*(1.+a[1][1]-a[0][0]-a[2][2]).max(0.).sqrt();[(a[0][2]-a[2][0])/s,(a[0][1]+a[1][0])/s,s/4.,(a[1][2]+a[2][1])/s]
    }else{
        let s=2.*(1.+a[2][2]-a[0][0]-a[1][1]).max(0.).sqrt();[(a[1][0]-a[0][1])/s,(a[0][2]+a[2][0])/s,(a[1][2]+a[2][1])/s,s/4.]
    };
    let n=q.iter().map(|x|x*x).sum::<f64>().sqrt();q.map(|x|x/n)
}
pub(super) fn slerp(a:[f64;4],mut b:[f64;4],t:f64)->[f64;4]{
    let mut dot=a.iter().zip(b).map(|(a,b)|a*b).sum::<f64>();
    if dot<0.{dot=-dot;b=b.map(|x|-x);}
    let th=dot.clamp(-1.,1.).acos();let s=th.sin();
    let (u,v)=if s.abs()>1e-8{(((1.-t)*th).sin()/s,(t*th).sin()/s)}else{(1.-t,t)};
    let q=std::array::from_fn::<_,4,_>(|i|u*a[i]+v*b[i]);let n=q.iter().map(|x|x*x).sum::<f64>().sqrt();q.map(|x|x/n)
}
pub(super) fn qmatrix(q:[f64;4])->Mat4{
    let [w,x,y,z]=q;
    Mat4{m:[[1.-2.*(y*y+z*z),2.*(x*y-w*z),2.*(x*z+w*y),0.],
        [2.*(x*y+w*z),1.-2.*(x*x+z*z),2.*(y*z-w*x),0.],
        [2.*(x*z-w*y),2.*(y*z+w*x),1.-2.*(x*x+y*y),0.],[0.,0.,0.,1.]]}
}
pub fn track_to_matrix(owner:Transform,target:Transform,track:TrackAxis,up:usize,target_z_up:bool,influence:f64)->Result<Mat4,AetherError>{
    if track.axis>2||up>2||!(0.0..=1.0).contains(&influence)||owner.scale.iter().any(|&v|v<=0.)
        ||owner.to_matrix().m.iter().flatten().chain(target.to_matrix().m.iter().flatten()).any(|x|!x.is_finite()){
        return Err(bad());
    }
    let om=owner.to_matrix();
    if influence==0.{return Ok(om);}
    let n0=(Vec3::from_array(target.location)-Vec3::from_array(owner.location)).try_normalize().unwrap_or(-Vec3::Z);
    let n=if track.negative{-n0}else{n0};
    let u=if target_z_up{col(target.to_matrix(),2)}else{Vec3::Z};
    let mut p=(u-n*n.dot(u)).try_normalize();
    if p.is_none(){p=Some(Vec3::Y);}
    let p=p.unwrap();let r=p.cross(n).try_normalize();
    let mut solved=Mat4::IDENTITY;
    if track.axis!=up{
        let Some(r)=r else{return Err(bad())};
        let j=3-track.axis-up;
        let sign=if matches!(track.axis as isize-up as isize,1|-2){1.}else{-1.};
        let cols=[(track.axis,n),(up,p),(j,r*sign)];
        for (c,v) in cols{let a=v.to_array();for i in 0..3{solved.m[i][c]=a[i];}}
    }
    let base=Transform{scale:[1.;3],location:[0.;3],..owner}.to_matrix();
    let rot=if influence<1.{qmatrix(slerp(quat(base),quat(solved),influence))}else{solved};
    let mut out=rot;
    for i in 0..3{for j in 0..3{out.m[i][j]*=owner.scale[j];}out.m[i][3]=owner.location[i];}
    Ok(out)
}

/// Convert the validated positive TRS result to the historical Euler XYZ transform API.
pub fn track_to_transform(owner:Transform,target:Transform,track:TrackAxis,up:usize,target_z_up:bool,influence:f64)->Result<Transform,AetherError>{
    let m=track_to_matrix(owner,target,track,up,target_z_up,influence)?;
    if influence==0.{return Ok(owner);}
    let r: [[f64;3];3]=std::array::from_fn(|i|std::array::from_fn(|j|m.m[i][j]/owner.scale[j]));
    let sy=(-r[2][0]).clamp(-1.,1.);
    let y=sy.asin();
    let (x,z)=if sy.abs()<1.-1e-12{(r[2][1].atan2(r[2][2]),r[1][0].atan2(r[0][0]))}
        else{((-r[1][2]).atan2(r[1][1]),0.)};
    Ok(Transform{rotation_euler:[x,y,z],..owner})
}
