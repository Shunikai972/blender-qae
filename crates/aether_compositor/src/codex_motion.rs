//! Blender 5.2.2 node_composite_vector_blur.cc CPU path.
use crate::{check_image, ImageBuffer, blender_ops_w269::ExtensionMode::Extend,
    blender_ops_w271_c::{sample_image,InterpMode::Bilinear}};
type V=[f32;2];
fn squared([x,y]:V)->f32{x*x+y*y}
fn priority(v:V,x:i32,y:i32)->u32{
    let l=(squared(v).sqrt().ceil() as u32).min(0x3fff);
    (l<<18)|((x as u32 & 511)<<9)|(y as u32 & 511)
}
fn motion(p:[f32;4],s:f32)->[V;2]{[[p[0]*s,p[1]*s],[-p[2]*s,-p[3]*s]]}

fn dilate(img:&ImageBuffer,shutter:f32)->Vec<[V;2]>{
    let w=img.width as i32;
    let (nx,ny)=((w+31)/32,(img.height as i32+31)/32);
    let mut tiles=vec![[[0.;2];2];(nx*ny) as usize];
    for (i,&p) in img.pixels.iter().enumerate(){
        let tile=&mut tiles[(i as i32/w/32*nx+(i as i32%w)/32) as usize];
        for (k,v) in [[p[0],p[1]],[p[2],p[3]]].into_iter().enumerate(){
            if squared(v)>squared(tile[k]){tile[k]=v}
        }
    }
    let mut out=vec![[[0.;2];2];tiles.len()];
    for (i,[[a,b],[c,d]]) in tiles.into_iter().enumerate(){
        let (x,y)=(i as i32%nx,i as i32/nx);
        let pair=motion([a,b,c,d],shutter);
        for [u,v] in pair{
            let end=|coord:i32,m:f32,n:i32|{
                let steps=(m.abs()/32.).ceil()*m.signum();
                (coord.saturating_add(steps as i32)).clamp(0,n-1)
            };
            let (xx,yy)=(end(x,u,nx),end(y,v,ny));
            let len=squared([u,v]).sqrt();
            let normal=if len>0.0{[-v/len,u/len]}else{[0.,0.]};
            for ty in y.min(yy)..=y.max(yy){
                for tx in x.min(xx)..=x.max(xx){
                    let distance=normal[0]*(x-tx) as f32+normal[1]*(y-ty) as f32;
                    if distance.abs()>=std::f32::consts::SQRT_2{continue}
                    let dst=&mut out[(ty*nx+tx) as usize];
                    for k in 0..2{
                        if priority(dst[k],tx,ty)<=priority(pair[k],x,y){dst[k]=pair[k]}
                    }
                }
            }
        }
    }
    out
}

/// RG and BA contain the two velocity vectors (pixels). Shutter covers both steps.
pub fn vector_blur(img:&ImageBuffer,depth:&ImageBuffer,speed:&ImageBuffer,samples:u16,shutter:f32)->Result<ImageBuffer,String>{
    check_image(img)?;
    for pass in [depth,speed]{
        check_image(pass)?;
        if pass.width!=img.width || pass.height!=img.height{return Err("Domain mismatch".into())}
    }
    if !shutter.is_finite() || speed.pixels.iter().flatten().any(|v|(v*shutter).abs()>1e8){
        return Err("Invalid shutter or velocity".into())
    }
    let shutter=shutter.max(0.0)*0.5;
    let samples=samples.clamp(1,256);
    let tiles=dilate(speed,shutter);
    let (w,h)=(img.width as i32,img.height as i32);
    let mut result=img.clone();
    for (i,p) in result.pixels.iter_mut().enumerate(){
        let (x,y)=(i as i32%w,i as i32/w);
        let noise=(52.9829189*(0.06711056*x as f32+0.00583715*y as f32).fract()).fract();
        let delta=(noise*2.0-8.0) as i32;
        let tile=tiles[(((y+delta)/32)*((w+31)/32)+(x+delta)/32) as usize];
        let center=motion(speed.pixels[i],shutter);
        let z=depth.pixels[i][0];
        let mut fg=[0.;4];
        let mut bg=[0.;4];
        let (mut front,mut back,mut count)=(0.,0.,1.);
        for k in 0..2{
            let center_len=squared(center[k]).sqrt();
            let max=if squared(tile[k]).sqrt()<center_len{center[k]}else{tile[k]};
            for dir in [max,center[k]]{
                let len=squared(dir).sqrt();
                if len<0.5{continue}
                let step=1.0/samples as f32;
                let mut t=noise*step;
                for _ in 0..samples{
                    let [du,dv]=dir.map(|v|v*t);
                    let u=(x as f32+0.5)/w as f32-du/w as f32;
                    let v=(y as f32+0.5)/h as f32-dv/h as f32;
                    let read=|source:&ImageBuffer|sample_image(source,u,v,Bilinear,Extend,Extend);
                    let m=motion(read(speed),shutter)[k];
                    let local=squared(m).sqrt();
                    if local<0.5 || du*m[0]+dv*m[1]>0.0{
                        let dz=100.0*(read(depth)[0]-z);
                        let a=(0.5+dz).clamp(0.,1.)*(center_len-len*t+1.).clamp(0.,1.);
                        let b=(0.5-dz).clamp(0.,1.)*(local-len*t+1.).clamp(0.,1.);
                        let color=read(img);
                        for c in 0..4{
                            fg[c]+=color[c]*b;
                            bg[c]+=color[c]*a;
                        }
                        back+=a;
                        front+=b;
                        count+=1.;
                    }
                    t+=step;
                }
            }
        }
        let base=1.0/(50.0*samples as f32*4.0);
        back+=base;
        let balance=(1.0-(front+back)/count).clamp(0.,1.);
        for c in 0..4{
            bg[c]+=p[c]*base;
            p[c]=(fg[c]+bg[c])/count+bg[c]/back*balance;
        }
    }
    Ok(result)
}
