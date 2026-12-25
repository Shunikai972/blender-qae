//! FBX authored cubic source curve semantics, separate from Blender's TRS import projection.
//! Source: pinned Blender extern/ufbx/ufbx.c key flags, tangent generation and cubic sampling.
//! Supports explicit user/broken, TCB and auto tangent flags; velocity metadata is not
//! applied, matching the pinned ufbx implementation. Endpoint extrapolation is clamped.
use super::{Curve,TICKS_PER_SECOND,AetherError,bad};
const CONSTANT:u32=2;
const LINEAR:u32=4;
const CUBIC:u32=8;
const TCB:u32=0x200;
const USER:u32=0x400;
const CLAMP:u32=0x1000;
const TIME_INDEPENDENT:u32=0x2000;
const CLAMP_PROGRESSIVE:u32=0x4000;
const WEIGHTED_RIGHT:u32=0x1000000;
const WEIGHTED_NEXT_LEFT:u32=0x2000000;
#[derive(Clone,Copy,Debug,PartialEq)]
pub struct SourceTangent{pub left:[f32;2],pub right:[f32;2]}
pub struct DetailedCurve{pub curve:Curve,pub attributes:Option<Vec<[f32;4]>>}
fn auto_slope(prev:f64,t:f64,next:f64,pv:f64,v:f64,nv:f64,wl:f32,wr:f32,bias:f32,flags:u32)->f32{
 if flags&CLAMP!=0&&(pv-v).abs().min((nv-v).abs())<=0.{return 0.;}
 let mut s=(nv-pv)/(next-prev);
 if flags&TIME_INDEPENDENT==0{
    let l=(v-pv)/(t-prev);let r=(nv-v)/(next-t);let a=(t-prev)/(next-prev);
    s=0.5*s+0.5*(l*(1.-a)+r*a);
    let b=(bias as f64).abs()/100.;
    if b>0.0001{
       let target=if bias>0.{r}else{l};let diff=target-s;
       s=s*(1.-b)+target*b;let abs=b-5.;
       if abs>0.{let sign=if diff.abs()>0.00001{diff}else{bias as f64};
          s+=abs*abs*(if sign>0.{1.}else{-1.})*40.;}
    }
 }
 if flags&CLAMP_PROGRESSIVE!=0{
    let sign=if s>=0.{1.}else{-1.};
    let d1=wl as f64*(t-prev);let d2=wr as f64*(next-t);
    let l=if d1>0.{(sign*(v-pv)/d1).max(0.)}else{0.};
    let r=if d2>0.{(sign*(nv-v)/d2).max(0.)}else{0.};
    s=sign*s.abs().min(l).min(r);
 }
 s as f32
}
fn auto_endpoint(t:f64,next:f64,v:f64,nv:f64,bias:f32,flags:u32)->f32{
 if flags&CLAMP_PROGRESSIVE!=0||flags&CLAMP!=0&&(nv-v).abs()<=0.{return 0.;}
 let mut s=(nv-v)/(next-t);
 if flags&TIME_INDEPENDENT==0{let a=(bias as f64).abs()/100.-5.;if a>0.{s+=a*a*(if bias>0.{1.}else{-1.})*40.;}}
 s as f32
}
fn tcb(tension:f64,cont:f64,bias:f64,sl:f64,sr:f64,edge:bool)->(f32,f32){
 let f=if edge{1.}else{0.5};
 let d0=f*(1.-tension)*(1.+bias);let d1=f*(1.-tension)*(1.-bias);
 ((d0*(1.-cont)*sl+d1*(1.+cont)*sr) as f32,(d0*(1.+cont)*sl+d1*(1.-cont)*sr) as f32)
}
impl DetailedCurve{
 pub fn source_tangents(&self)->Result<Vec<SourceTangent>,AetherError>{
    let c=&self.curve;let n=c.values.len();
    if n==0||c.key_times.len()!=n||c.flags.len()!=n||c.key_times.windows(2).any(|p|p[0]>=p[1])
       ||c.values.iter().any(|x|!x.is_finite()){return Err(bad("Invalid source animation data"));}
    let empty=[0.;4];let attrs=self.attributes.as_ref();
    if attrs.is_some_and(|x|x.len()!=n){return Err(bad("Invalid tangent attributes"));}
    let times=c.key_times.iter().map(|&x|x as f64/TICKS_PER_SECOND as f64).collect::<Vec<_>>();
    if times.windows(2).any(|p|p[0]>=p[1]){return Err(bad("Source tangent time precision lost"));}
    let mut left_slope=0f32;let mut left_weight=0.333333f32;let mut prev=0.;
    let mut result=Vec::with_capacity(n);
    for i in 0..n{
        let flags=c.flags[i] as u32;let value=c.values[i];let time=times[i];let next=times.get(i+1).copied().unwrap_or(time);
        let a=attrs.map_or(&empty,|x|&x[i]);
        let mut rs=a[0];let mut ns=a[1];let mut rw=0.333333f32;let mut nw=0.333333f32;
        if flags&(WEIGHTED_RIGHT|WEIGHTED_NEXT_LEFT)!=0{
            let packed=a[2].to_bits();
            if flags&WEIGHTED_RIGHT!=0{rw=(packed&0xffff) as f32*0.0001f32;}
            if flags&WEIGHTED_NEXT_LEFT!=0{nw=(packed>>16) as f32*0.0001f32;}
        }
        match flags&0xe{
            CONSTANT=>{rw=0.333333; nw=rw;rs=0.;ns=0.;}
            CUBIC=>{
                if attrs.is_none(){return Err(bad("Cubic source curve has no tangent data"));}
                if !rs.is_finite()||!ns.is_finite(){return Err(bad("Nonfinite source tangent"));}
                if flags&TCB!=0{
                    if !a[2].is_finite(){return Err(bad("Nonfinite TCB bias"));}
                    let l=if i>0&&time>prev{(value-c.values[i-1])/(time-prev)}else{0.};
                    let r=if i+1<n&&next>time{(c.values[i+1]-value)/(next-time)}else{0.};
                    (left_slope,rs)=tcb(a[0] as f64,a[1] as f64,a[2] as f64,l,r,i==0||i+1==n);
                    ns=0.;nw=0.333333;
                }else if flags&USER==0{
                    if i>0&&i+1<n&&prev<time&&next>time{
                        let f=|bias|auto_slope(prev,time,next,c.values[i-1],value,c.values[i+1],left_weight,rw,bias,flags);
                        if (left_slope+rs).abs()<=0.0001{rs=f(rs);left_slope=rs;}
                        else{left_slope=f(-left_slope);rs=f(rs);}
                    }else if i>0&&prev<time{
                        let s=auto_endpoint(prev,time,c.values[i-1],value,-left_slope,flags);left_slope=s;rs=s;
                    }else if i+1<n&&next>time{
                        let s=auto_endpoint(time,next,value,c.values[i+1],rs,flags);left_slope=s;rs=s;
                    }else{left_slope=0.;rs=0.;}
                }
            },
            LINEAR=>{rw=0.333333;nw=rw;rs=if next>time{((c.values[i+1]-value)/(next-time)) as f32}else{0.};ns=rs;}
            _=>return Err(bad("Unknown source curve interpolation")),
        }
        let left_dx=if time>prev{(left_weight as f64*(time-prev)) as f32}else{0.};
        let right_dx=if next>time{(rw as f64*(next-time)) as f32}else{0.};
        let tangent=SourceTangent{left:[left_dx,left_dx*left_slope],right:[right_dx,right_dx*rs]};
        if tangent.left.iter().chain(&tangent.right).any(|x|!x.is_finite()){return Err(bad("Nonfinite generated source tangent"));}
        result.push(tangent);left_slope=ns;left_weight=nw;prev=time;
    }
    Ok(result)
 }
 pub fn sample_source(&self,ticks:i64)->Result<f64,AetherError>{
    let c=&self.curve;
    if c.values.is_empty()||c.key_times.len()!=c.values.len()||c.flags.len()!=c.values.len()
       ||c.key_times.windows(2).any(|p|p[0]>=p[1])||c.values.iter().any(|x|!x.is_finite()){return Err(bad("Invalid source curve"));}
    let j=c.key_times.partition_point(|&t|t<=ticks);
    if j==0||j==c.values.len()||c.key_times[j-1]==ticks||c.flags[j-1]&0xe!=CUBIC as i32{return c.sample(ticks);}
    let i=j-1;let dt=(i128::from(c.key_times[j])-i128::from(c.key_times[i])) as f64/TICKS_PER_SECOND as f64;
    let x=(i128::from(ticks)-i128::from(c.key_times[i])) as f64/TICKS_PER_SECOND as f64/dt;
    let t=self.source_tangents()?;
    let x1=t[i].right[0] as f64/dt;let x2=1.-t[j].left[0] as f64/dt;
    if !(-1e-6..=1.000001).contains(&x1)||!(-1e-6..=1.000001).contains(&x2){
        return Err(bad("Source Bezier time handles outside interval"));
    }
    let bez=|p0:f64,p1:f64,p2:f64,p3:f64,z:f64|{
        let u=1.-z;u*u*u*p0+3.*u*u*z*p1+3.*u*z*z*p2+z*z*z*p3
    };
    let mut lo=0.;let mut hi=1.;
    for _ in 0..64{let z=(lo+hi)*0.5;if bez(0.,x1,x2,1.,z)<x{lo=z;}else{hi=z;}}
    let z=(lo+hi)*0.5;let a=c.values[i];let b=c.values[j];
    Ok(bez(a,a+t[i].right[1] as f64,b-t[j].left[1] as f64,b,z))
 }
 /// Separate interpolation projection when only authored TRS keys are imported as linear
 /// Blender F-curves. Source cubic tangents are not discarded by this operation.
 pub fn sample_linear_projection(&self,ticks:i64)->Result<f64,AetherError>{
    let c=&self.curve;if c.values.is_empty()||c.values.len()!=c.key_times.len()
       ||c.key_times.windows(2).any(|p|p[0]>=p[1])||c.values.iter().any(|x|!x.is_finite()){return Err(bad("Invalid projected source keys"));}
    let j=c.key_times.partition_point(|&t|t<=ticks);
    if j==0{return Ok(c.values[0]);}let i=j-1;
    if j==c.values.len()||c.key_times[i]==ticks{return Ok(c.values[i]);}
    let d=i128::from(c.key_times[j])-i128::from(c.key_times[i]);
    if d<=0{return Err(bad("Unordered projected source keys"));}
    let f=(i128::from(ticks)-i128::from(c.key_times[i])) as f64/d as f64;
    Ok(c.values[i]*(1.-f)+c.values[j]*f)
 }
}

#[cfg(test)]
mod tests{
    use super::*;
    fn pair(flags:i32,attrs:Option<Vec<[f32;4]>>)->DetailedCurve{
        DetailedCurve{curve:Curve{target_id:1,target:"x".into(),property:"Lcl Translation".into(),component:"d|X".into(),
            key_times:vec![0,TICKS_PER_SECOND],values:vec![0.,1.],flags:vec![flags;2]},attributes:attrs}
    }
    #[test]
    fn zero_slope_source_curve_is_not_linear_import_projection(){
        let c=pair((CUBIC|USER) as i32,Some(vec![[0.;4];2]));
        let t=TICKS_PER_SECOND/4;
        assert!((c.sample_source(t).unwrap()-0.15625).abs()<2e-6);
        assert_eq!(c.sample_linear_projection(t).unwrap(),0.25);
        assert!(c.curve.sample(t).is_err());
    }
    #[test]
    fn packed_decimal_weights_on_actual_neighbor_tangents(){
        let a=[2.,-3.,f32::from_bits(2500|5000<<16),0.];
        let c=pair((CUBIC|USER|WEIGHTED_RIGHT|WEIGHTED_NEXT_LEFT) as i32,Some(vec![a,[0.;4]]));
        let p=c.source_tangents().unwrap();
        assert_eq!(p[0].right,[0.25,0.5]);assert_eq!(p[1].left,[0.5,-1.5]);
        assert!(c.sample_source(TICKS_PER_SECOND/2).unwrap().is_finite());
    }
    #[test]
    fn absent_cubic_attributes_and_invalid_order_reject_sampling(){
        let c=pair(CUBIC as i32,None);
        assert!(c.sample_source(TICKS_PER_SECOND/2).is_err());
        let mut d=pair(LINEAR as i32,None);d.curve.key_times.reverse();
        assert!(d.sample_source(0).is_err());assert!(d.sample_linear_projection(0).is_err());
    }
    #[test]
    fn constant_next_and_endpoints_preserved_by_source_api(){
        let c=pair((CONSTANT|0x100) as i32,None);
        assert_eq!(c.sample_source(0).unwrap(),0.);
        assert_eq!(c.sample_source(TICKS_PER_SECOND/2).unwrap(),1.);
        assert_eq!(c.sample_source(TICKS_PER_SECOND*2).unwrap(),1.);
    }
}
