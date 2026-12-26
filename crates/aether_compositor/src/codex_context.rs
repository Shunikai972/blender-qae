//! Scene and pass driven Blender compositor operations. Coordinates start at bottom left.
use crate::{ImageBuffer,check_image,blender_ops_w271_smaa::smaa_float};
use std::collections::BTreeMap;
use aether_io::exr::{export_exr_rgba_f16,import_exr_rgba_f16};

type Output = Result<ImageBuffer,String>;

/// Read the simple RGBA half scanline profile implemented by aether_io.
pub fn image_exr(bytes:&[u8])->Output{
    let (width,height,pixels)=import_exr_rgba_f16(bytes).map_err(|e|e.to_string())?;
    let image=ImageBuffer{width,height,pixels};
    check_image(&image)?;
    Ok(image)
}

pub fn output_file_exr(img:&ImageBuffer,path:impl AsRef<std::path::Path>)->Result<(),String>{
    check_image(img)?;
    let bytes=export_exr_rgba_f16(img.width,img.height,&img.pixels).map_err(|e|e.to_string())?;
    std::fs::write(path,bytes).map_err(|e|e.to_string())
}

fn same(a:&ImageBuffer,b:&ImageBuffer)->Result<(),String>{
    check_image(b)?;
    if (a.width,a.height)!=(b.width,b.height){return Err("Domain mismatch".into())}
    Ok(())
}

pub fn id_mask(pass:&ImageBuffer,index:i32,aa:bool)->Output{
    check_image(pass)?;
    let mut mask=pass.clone();
    for p in &mut mask.pixels{
        let v=(p[0].round()==index.max(0) as f32) as u8 as f32;
        *p=[v,v,v,1.0];
    }
    Ok(if aa{smaa_float(&mask)}else{mask})
}

pub struct SceneTime {pub frame:i32,pub fps:u32,pub fps_base:f32}
impl SceneTime{
    pub fn seconds(&self)->Result<f32,String>{
        if self.fps==0 || self.fps_base<=0.0 || !self.fps_base.is_finite(){return Err("Invalid frame rate".into())}
        Ok(self.frame as f32/(self.fps as f32/self.fps_base))
    }
    pub fn factor(&self,start:i32,end:i32,curve:Option<&crate::blender_ops_w271_d::CurveTable>)->f32{
        let t=if self.frame<start{0.0}else if self.frame>end{1.0}else if start==end{0.0}
            else{(self.frame as i64-start as i64) as f32/(end as i64-start as i64) as f32};
        curve.map_or(t,|c|c.eval(true,t)).clamp(0.0,1.0)
    }
}

/// Passes are already resolved to the requested frame. Empty view selects the first socket.
pub fn switch_view<'a>(inputs:&[(&str,&'a ImageBuffer)],view:&str)->Result<&'a ImageBuffer,String>{
    let image=inputs.iter().find(|(name,_)|view.is_empty()||*name==view).ok_or("Missing view")?.1;
    check_image(image)?;
    Ok(image)
}

pub struct RenderLayers<'a>(pub BTreeMap<(&'a str,&'a str,&'a str),&'a ImageBuffer>);
impl<'a> RenderLayers<'a>{
    pub fn pass(&self,layer:&str,view:&str,pass:&str)->Result<&'a ImageBuffer,String>{
        let img=*self.0.get(&(layer,view,pass)).ok_or("Missing layer/view/pass")?;
        check_image(img)?;
        Ok(img)
    }
}

#[derive(Clone,Copy)]
pub enum Coordinates{Uniform,Normalized,Pixel}

pub fn image_coordinates(input:&ImageBuffer,display:[u32;2],offset:[i32;2],mode:Coordinates)->Output{
    check_image(input)?;
    if display.contains(&0){return Err("Empty display domain".into())}
    let mut result=input.clone();
    for (i,p) in result.pixels.iter_mut().enumerate(){
        *p=[0.0,0.0,0.0,1.0];
        let xy=[i as u32%input.width,i as u32/input.width];
        for c in 0..2{
            let x=xy[c] as f32+offset[c] as f32;
            let size=display[c] as f32;
            p[c]=match mode{
                Coordinates::Pixel=>x,
                Coordinates::Normalized=>(x+0.5)/size,
                Coordinates::Uniform=>(x+0.5-size*0.5)/display[0].max(display[1]) as f32*2.0
            };
        }
    }
    Ok(result)
}

pub struct CryptoResult{pub image:ImageBuffer,pub matte:ImageBuffer,pub pick:ImageBuffer}
/// Legacy and V2 share the same packed rank pairs after layer and ID resolution.
pub fn cryptomatte(img:&ImageBuffer,layers:&[&ImageBuffer],ids:&[f32])->Result<CryptoResult,String>{
    check_image(img)?;
    let first=layers.first().ok_or("No cryptomatte layers")?;
    for l in layers{same(img,l)?}
    let mut result=CryptoResult{image:img.clone(),matte:img.clone(),pick:img.clone()};
    for i in 0..img.pixels.len(){
        let id=first.pixels[i][0];
        let bits=id.to_bits();
        result.pick.pixels[i]=[id,(bits<<8) as f32/u32::MAX as f32,(bits<<16) as f32/u32::MAX as f32,1.0];
        let mut m=0.0;
        for l in layers{
            let [a,wa,b,wb]=l.pixels[i];
            for &id in ids{
                if a==id{m+=wa}
                if b==id{m+=wb}
            }
        }
        result.matte.pixels[i]=[m,m,m,1.0];
        result.image.pixels[i]=img.pixels[i].map(|v|v*m);
    }
    Ok(result)
}

#[path="codex_key_post.rs"]
pub mod key_post;

fn saturation_indices([r,g,b,_]:[f32;4])->[usize;3] {
    if r>g && r>b{[0,2,1]}else if g>b{[1,2,0]}else{[2,1,0]}
}
fn keyed_pixel(color:[f32;4],key:[f32;4],matte:f32,s:&KeySettings)->[f32;4] {
    let [a,b,c]=saturation_indices(key);
    let mut p=color.map(|v|v*matte);
    let t=s.despill_balance.clamp(0.0,1.0);
    let avg=p[b]*(1.0-t)+p[c]*t;
    p[a]-=((p[a]-avg)*s.despill_strength.max(0.0)).max(0.0);
    p
}

pub struct KeyResult{pub image:ImageBuffer,pub matte:ImageBuffer,pub edges:ImageBuffer}
pub struct KeySettings{
    pub balance:f32,pub levels:[f32;2],pub edge_radius:u8,pub tolerance:f32,
    pub despill_strength:f32,pub despill_balance:f32
}
impl Default for KeySettings{
    fn default()->Self{
        Self{balance:0.5,levels:[0.0,1.0],edge_radius:3,tolerance:0.1,despill_strength:1.0,despill_balance:0.5}
    }
}
/// Blender keying with optional screen, garbage and core passes. No pre/post processing.
pub fn keying(img:&ImageBuffer,key:&ImageBuffer,garbage:Option<&ImageBuffer>,core:Option<&ImageBuffer>,s:&KeySettings)->Result<KeyResult,String>{
    check_image(img)?;
    same(img,key)?;
    for m in [garbage,core].into_iter().flatten(){same(img,m)?}
    let mut result=KeyResult{image:img.clone(),matte:img.clone(),edges:img.clone()};
    let raw:Vec<f32>=img.pixels.iter().zip(&key.pixels).map(|(&color,&screen)|{
        let [a,b,c]=saturation_indices(screen);
        let sat=|p:[f32;4]|{
            let t=s.balance.clamp(0.0,1.0);
            let avg=p[b]*(1.0-t)+p[c]*t;
            (p[a]-avg)*(1.0-avg).abs()
        };
        let x=sat(color);
        let y=sat(screen);
        if color.iter().all(|&v|v>1.0)||x<0.0{1.0}else if x>=y{0.0}else{1.0-(x/y).clamp(0.0,1.0)}
    }).collect();
    let w=img.width as i32;
    let h=img.height as i32;
    let r=s.edge_radius as i32;
    for (i,&m) in raw.iter().enumerate(){
        let (x,y)=(i as i32%w,i as i32/w);
        let mut count=0;
        for dy in -r..=r{
            for dx in -r..=r{
                let j=((y+dy).clamp(0,h-1)*w+(x+dx).clamp(0,w-1)) as usize;
                count+=((raw[j]-m).abs()<s.tolerance.clamp(0.0,1.0)) as i32;
            }
        }
        let edge=(count as f32)<(2*r+1).pow(2) as f32*0.9;
        let [lo,hi]=s.levels.map(|v|v.clamp(0.0,1.0));
        let mut matte=if !edge && hi!=lo{((m-lo)/(hi-lo)).clamp(0.0,1.0)}else{m};
        if let Some(g)=garbage{matte=matte.min(1.0-g.pixels[i][0])}
        if let Some(c)=core{matte=matte.max(c.pixels[i][0])}
        let e=edge as u8 as f32;
        result.edges.pixels[i]=[e,e,e,1.0];
        result.matte.pixels[i]=[matte,matte,matte,1.0];
        result.image.pixels[i]=keyed_pixel(img.pixels[i],key.pixels[i],matte,s);
    }
    Ok(result)
}


pub struct ScreenMarker{pub position:[f32;2],pub color:[f32;4]}
/// Gaussian RBF over pre-sampled clip markers in normalized coordinates.
pub fn keying_screen(width:u32,height:u32,markers:&[ScreenMarker],smoothness:f32)->Output{
    if markers.is_empty() || width==0 || height==0 || width as u64*height as u64>16_777_216{
        return Err("Missing markers or invalid screen dimensions".into())
    }
    let factor=(0.15+0.85*smoothness.clamp(0.0,1.0)).recip().powi(2);
    let mut image=ImageBuffer::solid(width,height,[0.0;4]);
    for (i,p) in image.pixels.iter_mut().enumerate(){
        let x=(i as u32%width) as f32+0.5;
        let y=(i as u32/width) as f32+0.5;
        let mut total=0.0;
        for m in markers{
            let dx=x/width as f32-m.position[0];
            let dy=y/height as f32-m.position[1];
            let weight=(-(dx*dx+dy*dy)*factor).exp();
            total+=weight;
            for k in 0..4{p[k]+=weight*m.color[k]}
        }
        *p=p.map(|v|v/total);
    }
    check_image(&image)?;
    Ok(image)
}

/// Pure Rust joint bilateral approximation, not OpenImageDenoise. Alpha is preserved.
pub fn guided_denoise(img:&ImageBuffer,albedo:Option<&ImageBuffer>,normal:Option<&ImageBuffer>,radius:u8,sigma:f32)->Output{
    check_image(img)?;
    for g in [albedo,normal].into_iter().flatten(){same(img,g)?}
    if !sigma.is_finite() || sigma<1e-8{return Err("Invalid noise scale".into())}
    let mut out=img.clone();
    let (w,h)=(img.width as i32,img.height as i32);
    let r=radius as i32;
    for (i,p) in out.pixels.iter_mut().enumerate(){
        let (x,y)=(i as i32%w,i as i32/w);
        let mut sum=[0.0;3];
        let mut total=0.0;
        for b in (y-r).max(0)..=(y+r).min(h-1){
            for a in (x-r).max(0)..=(x+r).min(w-1){
                let j=(b*w+a) as usize;
                let dist=|g:&ImageBuffer| (0..3).map(|k|(g.pixels[i][k]-g.pixels[j][k]).powi(2)).sum::<f32>();
                let spatial=((a-x).pow(2)+(b-y).pow(2)) as f32/r.max(1).pow(2) as f32;
                let weight=(-2.0*spatial-dist(img)/(2.0*sigma*sigma)
                    -16.0*albedo.map_or(0.0,dist)-8.0*normal.map_or(0.0,dist)).exp();
                for k in 0..3{sum[k]+=weight*img.pixels[j][k]}
                total+=weight;
            }
        }
        for k in 0..3{p[k]=sum[k]/total}
    }
    check_image(&out)?;
    Ok(out)
}

pub struct Camera{
    pub focal_length_m:f32,pub focus_m:f32,pub f_stop:f32,
    pub pixels_per_meter:f32,pub max_radius_px:f32
}
impl Camera{
    /// Thin lens circle of confusion before Blender's morphological erosion.
    pub fn coc(&self,z:f32)->Result<f32,String>{
        let f=self.focal_length_m;
        if ![f,self.focus_m,self.f_stop,self.pixels_per_meter,self.max_radius_px,z].iter().all(|v|v.is_finite())
            || f<=0.0 || self.focus_m<=f || self.pixels_per_meter<=0.0 || self.max_radius_px<0.0 || z<=0.0{
            return Err("Invalid camera or depth".into())
        }
        let focus=f*self.focus_m/(self.focus_m-f);
        let diameter=if z==f{f/self.f_stop.max(0.001)}else{
            let object=f*z/(z-f);
            ((object-focus)*(f/(self.f_stop.max(0.001)*object))).abs()
        };
        Ok((diameter*0.5*self.pixels_per_meter).min(self.max_radius_px))
    }
}

fn gather_defocus(img:&ImageBuffer,radii:&[f32],kernel:&ImageBuffer)->Output{
    use crate::{blender_ops_w269::ExtensionMode::Extend,blender_ops_w271_c::{sample_image,InterpMode::Bilinear}};
    let (w,h)=(img.width as i32,img.height as i32);
    let mut out=img.clone();
    for (i,p) in out.pixels.iter_mut().enumerate(){
        let (x,y)=(i as i32%w,i as i32/w);
        let r=radii[i] as i32;
        let mut sum=[0.0;4];
        let mut total=[0.0;4];
        for b in -r..=r{
            for a in -r..=r{
                let j=((y+b).clamp(0,h-1)*w+(x+a).clamp(0,w-1)) as usize;
                let radius=radii[i].min(radii[j]);
                if a.abs().max(b.abs()) as f32>radius{continue}
                let uv=|v:i32|1.0-(v as f32+(radius+0.5))/(radius*2.0+1.0);
                let weights=sample_image(kernel,uv(a),uv(b),Bilinear,Extend,Extend);
                for k in 0..4{
                    sum[k]+=img.pixels[j][k]*weights[k];
                    total[k]+=weights[k];
                }
            }
        }
        for k in 0..4{p[k]=if total[k]==0.0{0.0}else{sum[k]/total[k]}}
    }
    Ok(out)
}

/// Gather defocus using a supplied circular or polygonal bokeh kernel.
pub fn defocus(img:&ImageBuffer,depth:&ImageBuffer,cam:&Camera,kernel:&ImageBuffer)->Output{
    check_image(img)?;
    same(img,depth)?;
    check_image(kernel)?;
    if cam.max_radius_px>512.0{return Err("Defocus radius above 512 px".into())}
    let radii=depth.pixels.iter().map(|p|cam.coc(p[0])).collect::<Result<Vec<_>,_>>()?;
    gather_defocus(img,&radii,kernel)
}

/// Depth-scaled defocus without a camera.
pub fn defocus_scaled(img:&ImageBuffer,depth:&ImageBuffer,z_scale:f32,max_radius:f32,flaps:i32,angle:f32)->Output{
    check_image(img)?;
    same(img,depth)?;
    if !z_scale.is_finite() || !max_radius.is_finite() || !angle.is_finite(){
        return Err("Defocus parameters must be finite".into())
    }
    if max_radius<0.0 || max_radius>512.0 || flaps!=0 {return Err("Unsupported scaled defocus radius or aperture".into())}
    let maxblur=max_radius;
    if maxblur<1.0{return Ok(img.clone())}
    let radii=depth.pixels.iter().map(|p|{
        let r=p[0]*z_scale;
        if r.is_nan(){0.0}else{r.clamp(0.0,maxblur)}
    }).collect::<Vec<_>>();
    let size=(2.0*maxblur.ceil()+1.0) as u32;
    let kernel=crate::blender_ops_w271_c::blender_bokeh_image(size,3,angle,1.0,0.0,0.0)?;
    gather_defocus(img,&radii,&kernel)
}

pub struct ImageInfo{
    pub resolution:[u32;2],pub dimensions:[u32;2],pub location:[f32;2],
    pub rotation:f32,pub scale:[f32;2]
}
/// Domain transform without shear, with supplied realized data size.
pub fn image_info(img:&ImageBuffer,transform:[[f32;3];2],dimensions:[u32;2])->Result<ImageInfo,String>{
    check_image(img)?;
    let [[a,b,x],[c,d,y]]=transform;
    if dimensions.contains(&0)||!transform.iter().flatten().all(|v|v.is_finite()){
        return Err("Invalid domain".into())
    }
    Ok(ImageInfo{resolution:[img.width,img.height],dimensions,location:[x,y],
        rotation:c.atan2(a),scale:[a.hypot(c),b.hypot(d)]})
}

#[derive(Clone,Copy,Debug,PartialEq)]
pub struct StripInfo{
    pub start:i32,pub end:i32,pub location:[f32;2],pub rotation:f32,pub scale:[f32;2]
}
pub fn strip_info(strips:&BTreeMap<String,StripInfo>,active:&str)->Result<StripInfo,String>{
    strips.get(active).copied().ok_or_else(||"Missing active sequencer strip".into())
}


/// Fractional coverage of a rasterized mask over shutter samples, in the red channel.
pub fn mask(samples:&[&ImageBuffer])->Output{
    let first=*samples.first().ok_or("Missing mask samples")?;
    check_image(first)?;
    let mut image=ImageBuffer::solid(first.width,first.height,[0.0;4]);
    for s in samples{
        same(first,s)?;
        for (p,q) in image.pixels.iter_mut().zip(&s.pixels){p[0]+=q[0]}
    }
    for p in &mut image.pixels{
        let v=p[0]/samples.len() as f32;
        *p=[v,v,v,1.0]
    }
    Ok(image)
}

pub use crate::codex_motion::vector_blur;

#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn packed_ranks(){
        let i=ImageBuffer::solid(1,1,[1.0;4]);
        let a=ImageBuffer::solid(1,1,[1.0,0.25,2.0,0.5]);
        let b=ImageBuffer::solid(1,1,[3.0,0.125,4.0,0.125]);
        let c=cryptomatte(&i,&[&a,&b],&[2.0,3.0]).unwrap();
        assert_eq!(c.image.pixels[0],[0.625;4]);
        assert_eq!(c.pick.pixels[0][0],1.0);
        assert!(cryptomatte(&i,&[],&[]).is_err());
    }
    #[test]
    fn scene_domain(){
        let i=ImageBuffer::solid(2,1,[1.0;4]);
        let b=ImageBuffer::solid(2,1,[0.0;4]);
        assert_eq!(mask(&[&i,&b]).unwrap().pixels[0],[0.5,0.5,0.5,1.0]);
        assert_eq!(switch_view(&[("right",&i),("left",&b)],"").unwrap().pixels,i.pixels);
        assert!(switch_view(&[("right",&i)],"left").is_err());
        assert_eq!(image_info(&i,[[2.,0.,1.],[0.,3.,1.]],[4,3]).unwrap().scale,[2.,3.]);
        let time=SceneTime{frame:5,fps:24,fps_base:1.0};
        assert_eq!(time.factor(5,5,None),0.);
        assert_eq!(time.factor(2,4,None),1.);
        assert_eq!(time.factor(6,7,None),0.);
    }
    #[test]
    fn filter_invariants(){
        let cam=Camera{focal_length_m:0.05,focus_m:2.0,f_stop:1.8,pixels_per_meter:40000.,max_radius_px:8.};
        assert_eq!(cam.coc(2.0).unwrap(),0.);
        assert!(cam.coc(1.0).unwrap()>0.);
        let mut i=ImageBuffer::solid(3,1,[1.;4]);
        i.pixels[1]=[0.;4];
        let z=ImageBuffer::solid(3,1,[2.;4]);
        let v=ImageBuffer::solid(3,1,[0.;4]);
        assert_eq!(vector_blur(&i,&z,&v,4,0.5).unwrap().pixels,i.pixels);
        assert_eq!(defocus(&i,&z,&cam,&z).unwrap().pixels,i.pixels);
        let d=guided_denoise(&i,None,None,2,1.0).unwrap();
        assert!(d.pixels[1][0]>0.);
        assert_eq!(d.pixels[1][3],0.);
        assert!(guided_denoise(&i,Some(&i),None,2,1.).unwrap().pixels[1][0]<d.pixels[1][0]);
    }
    #[test]
    fn exr_and_screen(){
        let img=keying_screen(2,1,&[ScreenMarker{position:[0.5,0.5],color:[0.,0.5,0.,1.]}],0.5).unwrap();
        let data=export_exr_rgba_f16(2,1,&img.pixels).unwrap();
        assert_eq!(image_exr(&data).unwrap().pixels,vec![[0.,0.5,0.,1.];2]);
    }
}

