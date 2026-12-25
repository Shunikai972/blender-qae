//! Blender 5.2.2 short2 corner-normal representation for flat (one-corner fan) faces.
//! Port of the basis/encode/decode path in mesh_normals.cc, based on the Blender GPL source.
#![forbid(unsafe_code)]
use aether_core::AetherError;
use aether_geometry::Mesh;
type V=[f32;3];
fn dot(a:V,b:V)->f32{a[0]*b[0]+a[1]*b[1]+a[2]*b[2]}
fn sub(a:V,b:V)->V{std::array::from_fn(|i|a[i]-b[i])}
fn scale(v:V,k:f32)->V{v.map(|a|a*k)}
fn norm(v:V)->V{let l=dot(v,v).sqrt();if l>0.{scale(v,1./l)}else{[0.;3]}}
fn cross(a:V,b:V)->V{[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]]}
fn approx_cos_inv(x:f32)->f32{
    let f=x.abs();let m=if f<1.{1.-(1.-f)}else{1.};
    let a=(1.-m).sqrt()*(std::f32::consts::FRAC_PI_2+m*(-0.213300989+m*(0.077980478-m*0.02164095)));
    if x<0.{std::f32::consts::PI-a}else{a}
}
fn pack(a:f32,reference:f32)->f32{
    let full=std::f32::consts::TAU;
    let x=if a>reference{-(full-a)/(full-reference)}else{a/reference};
    (x*32767.+0.5).floor()/32767.
}
fn unpack(x:f32,reference:f32)->f32{x*(if x>0.{reference}else{std::f32::consts::TAU-reference})}
fn one(n:V,first:V,last:V,authored:V)->V{
    let full=std::f32::consts::TAU;let t=0.9999;
    let d1=dot(first,n);let d2=dot(last,n);
    if d1.abs()>=t||d2.abs()>=t||(0..3).all(|i|(n[i]-authored[i]).abs()<1e-4)||authored==[0.;3]{return n;}
    let alpha_ref=(approx_cos_inv(d1)+approx_cos_inv(d2))*0.5;
    let u=norm(sub(first,scale(n,d1)));let v=norm(cross(n,u));
    let last=norm(sub(last,scale(n,d2)));let cos=dot(u,last);
    let beta_ref=if cos<t {let a=approx_cos_inv(cos);if dot(v,last)<0.{full-a}else{a}}else{full};
    if alpha_ref==0.||beta_ref==0.{return n;}
    let cos=dot(n,authored);let xa=pack(approx_cos_inv(cos),alpha_ref);if xa==0.{return n;}
    let xy=norm(sub(authored,scale(n,cos)));
    let cosb=dot(u,xy);let xb=if cosb<t{let a=approx_cos_inv(cosb);pack(if dot(v,xy)<0.{full-a}else{a},beta_ref)}else{0.};
    let alpha=unpack(xa,alpha_ref);let beta=unpack(xb,beta_ref);let(sa,ca)=alpha.sin_cos();let(sb,cb)=beta.sin_cos();
    std::array::from_fn(|i|n[i]*ca+u[i]*(sa*cb)+v[i]*(sa*sb))
}
/// Return the evaluated corner normals Blender can actually store, retaining the source arrays separately.
pub fn flat_corner_normals(mesh:&Mesh,authored:&[V])->Result<Vec<V>,AetherError>{
    let err=||AetherError::InvalidInput("Blender single-fan normal requires valid flat faces and finite unit corners".into());
    if mesh.faces.len()!=mesh.face_normals.len() || mesh.faces.iter().map(|f|f.vertices.len()).sum::<usize>()!=authored.len()||
       authored.iter().any(|&v|v.iter().any(|x|!x.is_finite())||(dot(v,v)-1.).abs()>1e-4){return Err(err());}
    let mut out=vec![];
    for (i,f) in mesh.faces.iter().enumerate(){
        if f.smooth||f.vertices.len()<3{return Err(err());}
        let vs=f.vertices.iter().map(|&i|mesh.vertices.get(i as usize).map(|p|p.map(|x|x as f32)).ok_or_else(err)).collect::<Result<Vec<_>,_>>()?;
        let n=mesh.face_normals[i].map(|x|x as f32);let len=vs.len();
        for j in 0..len{out.push(one(n,norm(sub(vs[(j+1)%len],vs[j])),norm(sub(vs[(j+len-1)%len],vs[j])),authored[out.len()]));}
    }Ok(out)
}
