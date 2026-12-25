//! World-space finite positive TRS constraint kernels. Blender 5.2 constraint.cc
//! loclike_evaluate, rotlike_evaluate, sizelike_evaluate, distlimit_evaluate, sizelimit_evaluate.
//! Explicit errors for unsupported non-positive/shear cases instead of a pretend no-op.
use aether_core::AetherError;
use aether_math::{Transform,Mat4,Vec3};
use super::track_to::{quat,slerp,qmatrix};
fn bad()->AetherError{AetherError::InvalidInput("Invalid constraint parameters or unsupported non-positive TRS".into())}
fn transform_ok(a:Transform)->bool{
 a.location.iter().chain(&a.rotation_euler).chain(&a.scale).all(|x|x.is_finite())&&a.scale.iter().all(|&x|x>0.)
}
fn validate(owner:Transform,target:Transform,w:f64)->Result<(),AetherError>{
 if transform_ok(owner)&&transform_ok(target)&&(0.0..=1.0).contains(&w){Ok(())}else{Err(bad())}
}
pub fn copy_location_world(mut owner:Transform,target:Transform,axes:[bool;3],invert:[bool;3],offset:bool,w:f64)->Result<Transform,AetherError>{
 validate(owner,target,w)?;
 for i in 0..3{if axes[i]{
    let t=target.location[i]*if invert[i]{-1.}else{1.}+if offset{owner.location[i]}else{0.};
    owner.location[i]=owner.location[i]*(1.-w)+t*w;
 }}
 Ok(owner)
}
#[derive(Clone,Copy,Debug)]pub enum ScaleOffset {None,Multiply,AddLegacy}
pub fn copy_scale_world(mut owner:Transform,target:Transform,axes:[bool;3],uniform:bool,power:f64,offset:ScaleOffset,w:f64)->Result<Transform,AetherError>{
 validate(owner,target,w)?;if !power.is_finite(){return Err(bad());}
 let raw=if uniform{[target.scale.iter().zip(axes).filter_map(|(&s,on)|on.then_some(s)).product::<f64>().cbrt();3]}else{target.scale};
 for i in 0..3{if uniform||axes[i]{
    let s=raw[i].powf(power);
    let s=match offset{ScaleOffset::None=>s,ScaleOffset::Multiply=>s*owner.scale[i],ScaleOffset::AddLegacy=>s+owner.scale[i]-1.};
    if !s.is_finite()||s<=0.{return Err(bad());}
    owner.scale[i]=owner.scale[i]*(1.-w)+s*w;
 }}
 Ok(owner)
}
pub fn limit_scale_world(mut owner:Transform,min:[Option<f64>;3],max:[Option<f64>;3],w:f64)->Result<Transform,AetherError>{
 validate(owner,Transform::default(),w)?;
 for i in 0..3{let mut s=owner.scale[i];
    if let Some(v)=min[i]{if !v.is_finite()||v<=0.{return Err(bad());}s=s.max(v);}
    if let Some(v)=max[i]{if !v.is_finite()||v<=0.{return Err(bad());}s=s.min(v);}
    owner.scale[i]=owner.scale[i]*(1.-w)+s*w;
 }
 Ok(owner)
}
#[derive(Clone,Copy,Debug)]pub enum DistanceMode {Inside,Outside,OnSurface}
/// Returns both transform and effective radius to permit the caller to persist Blender's
/// zero-radius-on-first-evaluation initialization.
pub fn limit_distance_world(mut owner:Transform,target:Transform,radius:f64,mode:DistanceMode,w:f64)->Result<(Transform,f64),AetherError>{
 validate(owner,target,w)?;if !radius.is_finite()||radius<0.{return Err(bad());}
 let p=Vec3::from_array(owner.location);let t=Vec3::from_array(target.location);let d=(p-t).length();
 let radius=if radius==0.{d}else{radius};
 let clamp=match mode{DistanceMode::Inside=>d>=radius,DistanceMode::Outside=>d<=radius,DistanceMode::OnSurface=>true};
 if clamp&&d>0.{let q=t+(p-t)*(radius/d);owner.location=(p*(1.-w)+q*w).to_array();}
 Ok((owner,radius))
}
#[derive(Clone,Copy,Debug)]pub enum EulerOrder {XYZ,XZY,YXZ,YZX,ZXY,ZYX}
impl EulerOrder{fn axes(self)->([usize;3],bool){match self{Self::XYZ=>([0,1,2],false),Self::XZY=>([0,2,1],true),
 Self::YXZ=>([1,0,2],true),Self::YZX=>([1,2,0],false),Self::ZXY=>([2,0,1],false),Self::ZYX=>([2,1,0],true)}}}
#[derive(Clone,Copy,Debug)]pub enum RotationMix {Replace,Add,Before,After,OffsetLegacy}
fn axis_rot(axis:usize,angle:f64)->Mat4{
 let(s,c)=angle.sin_cos();let mut m=Mat4::IDENTITY;let j=(axis+1)%3;let k=(axis+2)%3;
 m.m[j][j]=c;m.m[j][k]=-s;m.m[k][j]=s;m.m[k][k]=c;m
}
fn eulomat(e:[f64;3],order:EulerOrder)->Mat4{
 let (axes,_)=order.axes();let mut m=Mat4::IDENTITY;for i in axes{m=axis_rot(i,e[i]).mul_mat(m);}m
}
fn eul_candidates(m:Mat4,order:EulerOrder,epsilon:f64)->([f64;3],[f64;3]){
 let([i,j,k],neg)=order.axes();let m=m.m;
 let cy=m[i][i].hypot(m[j][i]);let mut a=[0.;3];let mut b=[0.;3];
 if cy>epsilon{
   a[i]=m[k][j].atan2(m[k][k]);a[j]=(-m[k][i]).atan2(cy);a[k]=m[j][i].atan2(m[i][i]);
   b[i]=(-m[k][j]).atan2(-m[k][k]);b[j]=(-m[k][i]).atan2(-cy);b[k]=(-m[j][i]).atan2(-m[i][i]);
 }else{a[i]=(-m[j][k]).atan2(m[j][j]);a[j]=(-m[k][i]).atan2(cy);b=a;}
 if neg{a=a.map(|x|-x);b=b.map(|x|-x);}
 (a,b)
}
fn wrap(e:[f64;3],old:[f64;3])->[f64;3]{
 std::array::from_fn(|i|{let d=e[i]-old[i];if d.abs()>std::f64::consts::PI{e[i]-std::f64::consts::TAU*(d/std::f64::consts::TAU).round()}else{e[i]}})
}
fn to_eul(m:Mat4,order:EulerOrder,old:Option<[f64;3]>)->[f64;3]{
 to_eul_eps(m,order,old,1e-6)
}
fn to_eul_eps(m:Mat4,order:EulerOrder,old:Option<[f64;3]>,epsilon:f64)->[f64;3]{
 let(a,b)=eul_candidates(m,order,epsilon);
 let(a,b,base)=if let Some(o)=old{(wrap(a,o),wrap(b,o),o)}else{(a,b,[0.;3])};
 let d=|e:[f64;3]|e.iter().zip(base).map(|(a,b)|(a-b).abs()).sum::<f64>();
 if d(a)>d(b){b}else{a}
}
pub fn copy_rotation_world(owner:Transform,target:Transform,axes:[bool;3],invert:[bool;3],order:EulerOrder,mix:RotationMix,w:f64)->Result<Mat4,AetherError>{
 validate(owner,target,w)?;if w==0.{return Ok(owner.to_matrix());}
 let rot=|t:Transform|Transform{scale:[1.;3],location:[0.;3],..t}.to_matrix();
 let r=rot(owner);let s=rot(target);
 let old=to_eul(r,order,None);let mut e=to_eul(s,order,Some(old));
 let offset=matches!(mix,RotationMix::OffsetLegacy);
 let def=if matches!(mix,RotationMix::Replace|RotationMix::OffsetLegacy){old}else{[0.;3]};
 for i in 0..3{
    if !axes[i]{e[i]=def[i];}else{
        if offset{e=to_eul(eulomat(e,order).mul_mat(axis_rot(i,old[i])),order,None);}
        if invert[i]{e[i]=-e[i];}
    }
 }
 if matches!(mix,RotationMix::Add){for i in 0..3{e[i]+=old[i];}}
 let new=eulomat(wrap(e,old),order);
 let solved=match mix{RotationMix::Before=>new.mul_mat(r),RotationMix::After=>r.mul_mat(new),_=>new};
 let mut result=if w==1.{solved}else{qmatrix(slerp(quat(r),quat(solved),w))};
 for i in 0..3{for j in 0..3{result.m[i][j]*=owner.scale[j];}result.m[i][3]=owner.location[i];}
 Ok(result)
}

/// Checked one-shot transform adapter for the historical XYZ Euler owner storage.
pub fn copy_rotation_transform(owner:Transform,target:Transform,axes:[bool;3],invert:[bool;3],order:EulerOrder,mix:RotationMix,w:f64)->Result<Transform,AetherError>{
 let matrix=copy_rotation_world(owner,target,axes,invert,order,mix,w)?;
 if w==0.{return Ok(owner);}
 let mut r=Mat4::IDENTITY;
 for i in 0..3{for j in 0..3{r.m[i][j]=matrix.m[i][j]/owner.scale[j];}}
 // For storage conversion, use a much smaller numerical singularity threshold than
 // Blender's compatible-Euler mixing algorithm. No change to solver semantics.
 let v=Transform{rotation_euler:to_eul_eps(r,EulerOrder::XYZ,Some(owner.rotation_euler),1e-12),..owner};
 let back=v.to_matrix();
 if back.m.iter().flatten().zip(matrix.m.iter().flatten()).any(|(a,b)|!a.is_finite()||(a-b).abs()>1e-9){
    return Err(AetherError::InvalidInput("Copy Rotation cannot roundtrip into XYZ TRS at required precision".into()));
 }
 Ok(v)
}
