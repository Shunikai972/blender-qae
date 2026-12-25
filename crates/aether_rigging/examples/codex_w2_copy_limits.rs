use aether_math::Transform;
use aether_rigging::constraints::copy_limits::*;
fn main(){
 let mut owner=Transform{location:[0.2,-0.4,0.7],rotation_euler:[0.3,-0.48,0.21],scale:[1.1,0.82,1.3]};
 let mut target=Transform{location:[1.3,1.1,-0.6],rotation_euler:[-0.2,0.37,1.2],scale:[0.7,1.3,1.7]};
 let masks=[[true,true,true],[true,false,true]];let mut rows=vec![];
 for (case,(re,te)) in [([0.3,-0.48,0.21],[-0.2,0.37,1.2]),([2.4,-1.05,2.1],[-2.7,0.91,-2.4])].into_iter().enumerate(){
    owner.rotation_euler=re;target.rotation_euler=te;
    for (name,order) in [("XYZ",EulerOrder::XYZ),("XZY",EulerOrder::XZY),("YXZ",EulerOrder::YXZ),("YZX",EulerOrder::YZX),("ZXY",EulerOrder::ZXY),("ZYX",EulerOrder::ZYX)]{
     for (label,mix) in [("REPLACE",RotationMix::Replace),("ADD",RotationMix::Add),("BEFORE",RotationMix::Before),("AFTER",RotationMix::After),("OFFSET",RotationMix::OffsetLegacy)]{
      for (j,mask) in masks.into_iter().enumerate(){for w in [0.37,1.]{
       let m=copy_rotation_world(owner,target,mask,[false,true,true],order,mix,w).unwrap();
       rows.push(format!("\"rotation.{case}.{name}.{label}.{j}.{w:?}\":{{\"matrix\":{:?}}}",m.m));
      }}
     }
    }
 }
 owner.rotation_euler=[0.3,-0.48,0.21];target.rotation_euler=[-0.2,0.37,1.2];
 for (j,mask) in masks.into_iter().enumerate(){for off in [false,true]{for w in [0.37,1.]{
    let m=copy_location_world(owner,target,mask,[true,false,true],off,w).unwrap().to_matrix();
    rows.push(format!("\"location.{j}.{}.{w:?}\":{{\"matrix\":{:?}}}",u8::from(off),m.m));
 }}}
 for (j,mask) in masks.into_iter().enumerate(){for uni in [false,true]{for (label,mode) in [("NONE",ScaleOffset::None),("MULTIPLY",ScaleOffset::Multiply),("ADD",ScaleOffset::AddLegacy)]{
   for power in [0.5,1.3]{for w in [0.37,1.]{
    let m=copy_scale_world(owner,target,mask,uni,power,mode,w).unwrap().to_matrix();
    rows.push(format!("\"scale.{j}.{}.{label}.{power:?}.{w:?}\":{{\"matrix\":{:?}}}",u8::from(uni),m.m));
   }}
 }}}
 for radius in [0.,0.5,3.]{for (label,mode) in [("LIMITDIST_INSIDE",DistanceMode::Inside),("LIMITDIST_OUTSIDE",DistanceMode::Outside),("LIMITDIST_ONSURFACE",DistanceMode::OnSurface)]{
    for w in [0.37,1.]{
       let (t,r)=limit_distance_world(owner,target,radius,mode,w).unwrap();
       rows.push(format!("\"distance.{radius:?}.{label}.{w:?}\":{{\"matrix\":{:?},\"radius\":{r}}}",t.to_matrix().m));
    }
 }}
 for w in [0.37,1.]{
    let m=limit_scale_world(owner,[Some(1.4),None,None],[None,Some(0.65),Some(0.92)],w).unwrap().to_matrix();
    rows.push(format!("\"scale_limit.{w:?}\":{{\"matrix\":{:?}}}",m.m));
 }
 println!("{{{}}}",rows.join(","));
}
