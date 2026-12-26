//! Explicit action clipping/time mapping and channel blending for NLA.
//! Sources: blenkernel/intern/nla.cc::nlastrip_get_frame_actionclip,
//! anim_sys.cc::nla_blend_value / nla_combine_value / nla_combine_quaternion.
#![forbid(unsafe_code)]
use super::{Action,Extrapolation};
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Blend {Replace,Add,Subtract,Multiply,Combine}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum Hold {None,Forward,Both}
#[derive(Debug,Clone,Copy,PartialEq,Eq)]
pub enum ChannelKind {Additive,Multiplicative,Quaternion}
pub struct Clip<'a> {
    pub action:&'a Action,
    pub scene_start:f64,
    pub scene_end:f64,
    pub action_start:f64,
    pub action_end:f64,
    pub scale:f64,
    pub repeat:f64,
    pub reverse:bool,
    pub hold:Hold,
    pub blend:Blend,
    pub influence:f64,
    pub blend_in:f64,
    pub blend_out:f64,
}
impl Clip<'_> {
    fn validate(&self)->Result<(),&'static str>{
        let values=[self.scene_start,self.scene_end,self.action_start,self.action_end,self.scale,self.repeat,self.influence,self.blend_in,self.blend_out];
        if values.iter().any(|x|!x.is_finite())||self.scene_start>self.scene_end||self.action_start>=self.action_end
            ||self.scale<=0.||self.repeat<=0.||!(0.0..=1.0).contains(&self.influence)||self.blend_in<0.||self.blend_out<0.{
            return Err("invalid NLA clip");
        }
        Ok(())
    }
    /// Map an explicit scene time inside a clip to action time. Whole repeats retain last key at the final edge.
    pub fn action_time(&self,t:f64)->Result<f64,&'static str>{
        self.validate()?;
        if !t.is_finite()||t<self.scene_start||t>self.scene_end{return Err("scene time outside clip");}
        let length=self.action_end-self.action_start;
        let endpoint=(self.scene_end-t).abs()<=1e-7&&(self.repeat-self.repeat.floor()).abs()<=1e-7;
        let phase=if endpoint{length}else{(t-self.scene_start).rem_euclid(length*self.scale)/self.scale};
        Ok(if self.reverse{self.action_end-phase}else{self.action_start+phase})
    }
    fn influence_at(&self,t:f64)->f64{
        // Matches Blender anim_sys.cc::nlastrip_get_influence: blend_in takes precedence over blend_out.
        let t=t.clamp(self.scene_start,self.scene_end);
        let w=if self.blend_in>0. && t<=self.scene_start+self.blend_in{
            ((t-self.scene_start)/self.blend_in).clamp(0.,1.)
        }else if self.blend_out>0. && t>=self.scene_end-self.blend_out{
            ((self.scene_end-t)/self.blend_out).clamp(0.,1.)
        }else{1.};
        self.influence*w
    }
}
/// Ordered bottom-to-top stack of action-only tracks; clips within one track do not overlap.
/// Separate transitions, metas, and animated strip-time are not represented by this type.
pub struct Track<'a>{pub clips:Vec<Clip<'a>>,pub mute:bool}
fn qnorm(q:[f64;4])->Result<[f64;4],&'static str>{
    let d=q.iter().map(|x|x*x).sum::<f64>().sqrt();
    if d<1e-12||!d.is_finite(){return Err("degenerate quaternion");}
    Ok(q.map(|x|x/d))
}
fn quaternion_combine(lower:[f64;4],upper:[f64;4],w:f64)->Result<[f64;4],&'static str>{
    // Blender pow_qt_fl_normalized preserves the sign of the authored quaternion.
    let a=qnorm(lower)?;let q=qnorm(upper)?;
    let angle=q[0].clamp(-1.,1.).acos();let axis_len=q[1..].iter().map(|x|x*x).sum::<f64>().sqrt();
    let u=if axis_len>1e-12{(angle*w).sin()/axis_len}else{0.};
    let b=[(angle*w).cos(),u*q[1],u*q[2],u*q[3]];
    Ok([a[0]*b[0]-a[1]*b[1]-a[2]*b[2]-a[3]*b[3],
        a[0]*b[1]+a[1]*b[0]+a[2]*b[3]-a[3]*b[2],
        a[0]*b[2]-a[1]*b[3]+a[2]*b[0]+a[3]*b[1],
        a[0]*b[3]+a[1]*b[2]-a[2]*b[1]+a[3]*b[0]])
}
/// Evaluate explicit RNA channel values. Missing channels leave lower values unchanged.
/// For Combine, defaults are property defaults, not currently edited values.
pub fn evaluate_channel(tracks:&[Track<'_>],path:&str,kind:ChannelKind,base:&[f64],t:f64)->Result<Vec<f64>,&'static str>{
    if !t.is_finite()||base.is_empty()||base.iter().any(|v|!v.is_finite())||(kind==ChannelKind::Quaternion&&base.len()!=4){
        return Err("invalid NLA channel");
    }
    let mut result=base.to_vec();
    for tr in tracks{
        for c in &tr.clips{c.validate()?;}
        if tr.clips.windows(2).any(|p|p[0].scene_end>p[1].scene_start){return Err("overlapping or unordered clips on same track");}
        if tr.mute{continue;}
        let idx=tr.clips.partition_point(|c|c.scene_start<=t);
        let c=if idx==0 {tr.clips.first().filter(|c|c.hold==Hold::Both)}else{
            tr.clips.get(idx-1).filter(|c|t<=c.scene_end||c.hold!=Hold::None)};
        let Some(c)=c else{continue};
        let time=c.action_time(t.clamp(c.scene_start,c.scene_end))?;
        let w=c.influence_at(t);let mut upper=vec![None;base.len()];
        for f in c.action.fcurves.iter().filter(|f|f.data_path==path&&f.array_index<base.len()){
            if f.keyframes.is_empty(){continue;}
            if upper[f.array_index].is_some(){return Err("duplicate action channel");}
            let v=f.evaluate_with_extrapolation(time,Extrapolation::Constant);
            if !v.is_finite(){return Err("invalid action channel");}
            upper[f.array_index]=Some(v);
        }
        if w==0.{continue;}
        if c.blend==Blend::Combine&&kind==ChannelKind::Quaternion{
            if upper.iter().all(Option::is_none){continue;}
            let q: [f64;4]=std::array::from_fn(|i|upper[i].unwrap_or(base[i]));
            result=quaternion_combine(result.as_slice().try_into().unwrap(),q,w)?.to_vec();
            continue;
        }
        for i in 0..base.len(){
            let Some(v)=upper[i] else{continue};
            let a=result[i];
            result[i]=match c.blend{
                Blend::Replace=>a*(1.-w)+v*w,
                Blend::Add=>a+v*w,Blend::Subtract=>a-v*w,
                Blend::Multiply=>w*(a*v)+(1.-w)*a,
                Blend::Combine if kind==ChannelKind::Multiplicative=>a*(v/if base[i]==0.{1.}else{base[i]}).powf(w),
                Blend::Combine=>a+(v-base[i])*w,
            };
            if !result[i].is_finite(){return Err("nonfinite channel after blend");}
        }
    }
    Ok(result)
}
