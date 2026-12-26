//! CPU kernels based on Blender 5.2.2 blenlib/intern/{math_interp,noise}.cc.
use crate::{ImageBuffer,blender_ops_w269::ExtensionMode,blender_ops_w271_c::fetch_wrap};
pub fn noise(x:u32,y:u32)->f32{
 let mut c=0xdeadbeefu32+21;
 let mut a=c.wrapping_add(x);
 let mut b=c.wrapping_add(y);
 c=(c^b).wrapping_sub(b.rotate_left(14));
 a=(a^c).wrapping_sub(c.rotate_left(11));
 b=(b^a).wrapping_sub(a.rotate_left(25));
 c=(c^b).wrapping_sub(b.rotate_left(16));
 a=(a^c).wrapping_sub(c.rotate_left(4));
 b=(b^a).wrapping_sub(a.rotate_left(14));
 c=(c^b).wrapping_sub(b.rotate_left(24));
 c as f32 / u32::MAX as f32
}
pub fn bicubic(img:&ImageBuffer,tx:f32,ty:f32,ex:ExtensionMode,ey:ExtensionMode)->[f32;4]{
 fn weights(v:f32)->[f32;4]{
 let t=v-v.floor();
 let s=1.0-t;
 [s*s*s/6.0,(4.0-6.0*t*t+3.0*t*t*t)/6.0,(4.0-6.0*s*s+3.0*s*s*s)/6.0,t*t*t/6.0]
 }
 let (x,y)=(tx-0.5,ty-0.5);
 let mut out=[0.0;4];
 for (j,wy) in weights(y).into_iter().enumerate(){
 for (i,wx) in weights(x).into_iter().enumerate(){
 let p=fetch_wrap(img,(x.floor() as i32).saturating_add(i as i32-1),(y.floor() as i32).saturating_add(j as i32-1),ex,ey);
 for k in 0..4{out[k]+=p[k]*(wx*wy)}
 }}
 out
}
#[rustfmt::skip]
const W:[f32;256]=[1.0,        0.990965,   0.982,      0.973105,   0.96428,    0.955524,   0.946836,
    0.938216,   0.929664,   0.921178,   0.912759,   0.904405,   0.896117,   0.887893,
    0.879734,   0.871638,   0.863605,   0.855636,   0.847728,   0.839883,   0.832098,
    0.824375,   0.816712,   0.809108,   0.801564,   0.794079,   0.786653,   0.779284,
    0.771974,   0.76472,    0.757523,   0.750382,   0.743297,   0.736267,   0.729292,
    0.722372,   0.715505,   0.708693,   0.701933,   0.695227,   0.688572,   0.68197,
    0.67542,    0.66892,    0.662471,   0.656073,   0.649725,   0.643426,   0.637176,
    0.630976,   0.624824,   0.618719,   0.612663,   0.606654,   0.600691,   0.594776,
    0.588906,   0.583083,   0.577305,   0.571572,   0.565883,   0.56024,    0.55464,
    0.549084,   0.543572,   0.538102,   0.532676,   0.527291,   0.521949,   0.516649,
    0.511389,   0.506171,   0.500994,   0.495857,   0.490761,   0.485704,   0.480687,
    0.475709,   0.470769,   0.465869,   0.461006,   0.456182,   0.451395,   0.446646,
    0.441934,   0.437258,   0.432619,   0.428017,   0.42345,    0.418919,   0.414424,
    0.409963,   0.405538,   0.401147,   0.39679,    0.392467,   0.388178,   0.383923,
    0.379701,   0.375511,   0.371355,   0.367231,   0.363139,   0.359079,   0.355051,
    0.351055,   0.347089,   0.343155,   0.339251,   0.335378,   0.331535,   0.327722,
    0.323939,   0.320186,   0.316461,   0.312766,   0.3091,     0.305462,   0.301853,
    0.298272,   0.294719,   0.291194,   0.287696,   0.284226,   0.280782,   0.277366,
    0.273976,   0.270613,   0.267276,   0.263965,   0.26068,    0.257421,   0.254187,
    0.250979,   0.247795,   0.244636,   0.241502,   0.238393,   0.235308,   0.232246,
    0.229209,   0.226196,   0.223206,   0.220239,   0.217296,   0.214375,   0.211478,
    0.208603,   0.20575,    0.20292,    0.200112,   0.197326,   0.194562,   0.191819,
    0.189097,   0.186397,   0.183718,   0.18106,    0.178423,   0.175806,   0.17321,
    0.170634,   0.168078,   0.165542,   0.163026,   0.16053,    0.158053,   0.155595,
    0.153157,   0.150738,   0.148337,   0.145955,   0.143592,   0.141248,   0.138921,
    0.136613,   0.134323,   0.132051,   0.129797,   0.12756,    0.125341,   0.123139,
    0.120954,   0.118786,   0.116635,   0.114501,   0.112384,   0.110283,   0.108199,
    0.106131,   0.104079,   0.102043,   0.100023,   0.0980186,  0.09603,    0.094057,
    0.0920994,  0.0901571,  0.08823,    0.0863179,  0.0844208,  0.0825384,  0.0806708,
    0.0788178,  0.0769792,  0.0751551,  0.0733451,  0.0715493,  0.0697676,  0.0679997,
    0.0662457,  0.0645054,  0.0627786,  0.0610654,  0.0593655,  0.0576789,  0.0560055,
    0.0543452,  0.0526979,  0.0510634,  0.0494416,  0.0478326,  0.0462361,  0.0446521,
    0.0430805,  0.0415211,  0.039974,   0.0384389,  0.0369158,  0.0354046,  0.0339052,
    0.0324175,  0.0309415,  0.029477,   0.0280239,  0.0265822,  0.0251517,  0.0237324,
    0.0223242,  0.020927,   0.0195408,  0.0181653,  0.0168006,  0.0154466,  0.0141031,
    0.0127701,  0.0114476,  0.0101354,  0.00883339, 0.00754159, 0.00625989, 0.00498819,
    0.00372644, 0.00247454, 0.00123242, 0.0,];
pub fn ewa(img:&ImageBuffer,uv:[f32;2], [dx,dy]:[[f32;2];2],ex:ExtensionMode,ey:ExtensionMode)->[f32;4]{
 let w=img.width as f32;
 let h=img.height as f32;
 let s=w.sqrt();
 let q=h/s;
 let (ux,vx,uy,vy)=(dx[0]*s,dx[1]*q,dy[0]*s,dy[1]*q);
 let mut a=vx*vx+vy*vy;
 let mut b=-2.0*(ux*vx+uy*vy);
 let mut c=ux*ux+uy*uy;
 let mut det=a*c-b*b*0.25;
 let r=((a-c)*(a-c)+b*b).sqrt();
 let axis=|z:f32,fallback:f32|if det<=1e-5 || z<=0.0 {fallback.sqrt()} else {(2.0*det/z).sqrt()};
 let major=axis(a+c-r,a.max(c)).powi(2);
 let minor=axis(a+c+r,0.0).powi(2);
 let limit=0.765625/w;
 if minor<limit{
 if major<limit{a=limit;c=limit;b=0.0;det=a*c}
 else{
 let theta=0.5*(b.atan2(a-c)+std::f32::consts::PI);
 let ct=theta.cos().powi(2);
 a=major*(1.0-ct)+limit*ct;
 b=(limit-major)*(2.0*theta).sin();
 c=major*ct+limit*(1.0-ct);
 det=major*limit;
 }}
 let bounds=|u:f32,r:f32|((u-r).floor().max(u.trunc()-255.0) as i32,(u+r).ceil().min(u.trunc()+255.0) as i32);
 let (x0,x1)=bounds(uv[0]*w,s*c.sqrt());
 let (y0,y1)=bounds(uv[1]*h,s*a.sqrt());
 let scale=256.0/(det*w);
 a*=scale;b*=scale;c*=scale;
 let u=x0 as f32-(uv[0]*w-0.5);
 let mut out=[0.0;4];
 let mut total=0.0;
 for y in y0..=y1{
 let v=y as f32-(uv[1]*h-0.5);
 let mut dq=a*(2.0*u+1.0)+b*v;
 let mut d=(c*v+b*u)*v+a*u*u;
 for x in x0..=x1{
 if d<256.0{
 let wt=W[d as usize];
 let p=fetch_wrap(img,x,y,ex,ey);
 for k in 0..4{out[k]+=p[k]*wt}
 total+=wt;
 }
 d+=dq;dq+=2.0*a;
 }}
 if total>0.0 {out.map(|x|x*total.recip())}else{out}
}
