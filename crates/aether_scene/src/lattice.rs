//! Native tensor-product lattice deform matching Blender BKE_lattice_deform_coords.
//! Supports explicit regular rest grid, arbitrary affine spaces, all four basis
//! interpolations, boundary clamp, modifier and control-point weighting.
use aether_core::AetherError;
use aether_math::{Mat4,Vec3};
use serde::{Deserialize,Serialize};
fn bad(s:&str)->AetherError{AetherError::InvalidInput(s.into())}
#[derive(Debug,Clone,Copy,Serialize,Deserialize)]
pub enum LatticeBasis{Linear,Cardinal,BSpline,CatmullRom}
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct Lattice {
    pub dims:[usize;3],
    pub origin:[f64;3],
    pub step:[f64;3],
    pub basis:[LatticeBasis;3],
    /// Local-space displacements, indexed U fastest, V, then W.
    pub displacements:Vec<[f64;3]>,
    pub control_weights:Option<Vec<f64>>,
}
fn basis(t:f64,b:LatticeBasis)->[f64;4]{
    let t2=t*t;let t3=t2*t;
    match b{
        LatticeBasis::Linear=>[0.,1.-t,t,0.],
        LatticeBasis::BSpline=>[(-t3+3.*t2-3.*t+1.)/6.,0.5*t3-t2+2./3.,-0.5*t3+0.5*t2+0.5*t+1./6.,t3/6.],
        LatticeBasis::Cardinal|LatticeBasis::CatmullRom=>{
            let f=if matches!(b,LatticeBasis::Cardinal){0.71}else{0.5};
            [-f*t3+2.*f*t2-f*t,(2.-f)*t3+(f-3.)*t2+1.,(f-2.)*t3+(3.-2.*f)*t2+f*t,f*t3-f*t2]
        }
    }
}
impl Lattice{
    pub fn deform(&self,coords:&[[f64;3]],object_world:Mat4,lattice_world:Mat4,strength:f64,weights:Option<&[f64]>,invert:bool)->Result<Vec<[f64;3]>,AetherError>{
        let n=self.dims.into_iter().try_fold(1usize,|a,b|a.checked_mul(b)).ok_or_else(||bad("Lattice size overflow"))?;
        if self.dims.iter().any(|&v|v==0||v>1024)||n>1_048_576||self.displacements.len()!=n||
            self.origin.iter().any(|v|!v.is_finite())||self.step.iter().enumerate().any(|(i,v)|!v.is_finite()||(self.dims[i]>1&&*v<=0.))||
            self.displacements.iter().flatten().any(|v|!v.is_finite())||!strength.is_finite()||coords.iter().flatten().any(|v|!v.is_finite())||
            self.control_weights.as_ref().is_some_and(|w|w.len()!=n||w.iter().any(|v|!v.is_finite()||!(0.0..=1.0).contains(v)))||
            weights.is_some_and(|w|w.len()!=coords.len()||w.iter().any(|v|!v.is_finite()||!(0.0..=1.0).contains(v))){
            return Err(bad("Invalid lattice geometry or weights"))
        }
        let orm=object_world;let lm=lattice_world;
        if [orm,lm].iter().any(|m|m.m.iter().flatten().any(|v|!v.is_finite())||m.m[3]!=[0.,0.,0.,1.]){return Err(bad("Invalid affine lattice space"))}
        let to_lat=lm.inverse_affine().ok_or_else(||bad("Singular lattice transform"))?.mul_mat(orm);
        let back=to_lat.inverse_affine().ok_or_else(||bad("Singular object transform"))?;
        let delta:Vec<_>=self.displacements.iter().map(|&v|back.transform_vector(Vec3::from_array(v))).collect();
        let mut out=Vec::with_capacity(coords.len());
        for (i,&v) in coords.iter().enumerate(){
            let weight=strength*weights.map_or(1.,|w|if invert{1.-w[i]}else{w[i]});
            let p=Vec3::from_array(v);let l=to_lat.transform_point(p).to_array();
            let (mut index,mut factor)=([[0usize;4];3],[[0.;4];3]);
            for a in 0..3{
                if self.dims[a]==1{factor[a]=[0.,1.,0.,0.];continue}
                let u=((l[a]-self.origin[a])/self.step[a]).clamp(-2.,self.dims[a] as f64);
                let ui=u.floor();
                factor[a]=basis(u-ui,self.basis[a]);
                index[a]=std::array::from_fn(|b|(ui as isize+b as isize-1).clamp(0,self.dims[a] as isize-1) as usize);
            }
            let mut d=Vec3::ZERO;let mut control_blend=0.;
            for w in 0..4{for v in 0..4{for u in 0..4{
                let idx=index[0][u]+self.dims[0]*(index[1][v]+self.dims[1]*index[2][w]);
                let f=weight*factor[2][w]*factor[1][v]*factor[0][u];
                d=d+delta[idx]*f;
                if let Some(c)=&self.control_weights{control_blend+=f*c[idx]}
            }}}
            if self.control_weights.is_some(){d=d*control_blend}
            let q=(p+d).to_array();
            if q.iter().any(|v|!v.is_finite()){return Err(bad("Nonfinite lattice output"))}
            out.push(q);
        }
        Ok(out)
    }
}
