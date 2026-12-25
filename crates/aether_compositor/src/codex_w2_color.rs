//! Explicit Blender compositor color-node parameters. Legacy AETHER color APIs
//! use different normalized parameter conventions and retain their behavior.
use crate::ImageBuffer;
use serde::{Deserialize,Serialize};

#[derive(Debug,Clone,Copy,Serialize,Deserialize)]
#[serde(rename_all="snake_case")]
pub enum Over { Over, Disjoint, Conjoint }
#[derive(Debug,Clone,Serialize,Deserialize)]
#[serde(tag="type",rename_all="snake_case")]
pub enum BlenderColorOp{
    Exposure{stops:f32},
    BrightContrast{brightness:f32,contrast:f32},
    Invert{factor:f32,color:bool,alpha:bool},
    SetAlpha{alpha:f32,replace:bool},
    AlphaConvert{premultiply:bool},
    AlphaOver{factor:f32,straight_alpha:bool,mode:Over},
}
impl BlenderColorOp{
    pub(crate) fn needs_foreground(&self)->bool{matches!(self,Self::AlphaOver{..})}
    pub fn apply(&self,bg:&ImageBuffer,fg:Option<&ImageBuffer>)->Result<ImageBuffer,String>{
        crate::check_image(bg)?;
        if let Some(f)=fg{
            crate::check_image(f)?;
            if f.width!=bg.width||f.height!=bg.height{return Err("Color node canvases have different dimensions; explicitly align before combining".into());}
        }
        let values:Vec<f32>=match self{
            Self::Exposure{stops}=>vec![*stops],
            Self::BrightContrast{brightness,contrast}=>vec![*brightness,*contrast],
            Self::Invert{factor,..}|Self::AlphaOver{factor,..}=>vec![*factor],
            Self::SetAlpha{alpha,..}=>vec![*alpha],
            Self::AlphaConvert{..}=>vec![],
        };
        if values.iter().any(|v|!v.is_finite()){return Err("Non-finite color parameter".into())}
        if self.needs_foreground()&&fg.is_none(){return Err("Foreground required".into())}
        let mut pixels=Vec::with_capacity(bg.pixels.len());
        for (i,&p) in bg.pixels.iter().enumerate(){
            let mut out=p;
            match *self{
                Self::Exposure{stops}=>{let b=2f32.powf(stops);for c in 0..3{out[c]=p[c]*b;}}
                Self::BrightContrast{brightness,contrast}=>{
                    let b=brightness/100.;let d=contrast/200.;
                    let (a,t)=if contrast>0.{let a=1./(1.-2.*d).max(f32::EPSILON);(a,a*(b-d))}else{let a=(1.+2.*d).max(0.);(a,a*b-d)};
                    for c in 0..3{out[c]=a*p[c]+t;}
                }
                Self::Invert{factor,color,alpha}=>{
                    for c in 0..4{if (c<3&&color)||(c==3&&alpha){out[c]=p[c]*(1.-factor)+(1.-p[c])*factor;}}
                }
                Self::SetAlpha{alpha,replace}=>{if replace{out[3]=alpha;}else{out=p.map(|v|v*alpha);}}
                Self::AlphaConvert{premultiply}=>{
                    for c in 0..3{out[c]=if premultiply{p[c]*p[3]}else if p[3]==0.{p[c]}else{p[c]/p[3]};}
                }
                Self::AlphaOver{factor,straight_alpha,mode}=>{
                    let f=fg.unwrap().pixels[i];let a=f[3].clamp(0.,1.);let b=p[3].clamp(0.,1.);
                    let associated=if straight_alpha{[f[0]*a,f[1]*a,f[2]*a,a]}else{f};
                    let scale=match mode{
                        Over::Over=>1.-a,
                        Over::Disjoint=>if a+b<1.{1.}else if b==0.{0.}else{(1.-a)/b},
                        Over::Conjoint=>if a>b||b==0.{if a>b{0.}else{1.}}else{1.-a/b},
                    };
                    for c in 0..4{let mixed=associated[c]+p[c]*scale;out[c]=p[c]*(1.-factor)+mixed*factor;}
                }
            }
            if out.iter().any(|v|!v.is_finite()){return Err("Non-finite output color".into())}
            pixels.push(out);
        }
        Ok(ImageBuffer{width:bg.width,height:bg.height,pixels})
    }
}
