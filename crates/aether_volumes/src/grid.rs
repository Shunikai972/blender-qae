//! Sparse uniform grids. Active topology is explicit, inactive samples use background.
use std::collections::BTreeMap;
pub type Index=[i32;3];
pub type ScalarGrid=Grid<1>;
pub type VectorGrid=Grid<3>;
#[derive(Clone,Debug)]
pub struct Grid<const N:usize>{
    pub values:BTreeMap<Index,[f64;N]>,
    pub background:[f64;N],
    origin:[f64;3],
    voxel_size:f64,
}
#[derive(Clone,Copy,Debug)]
pub enum Boolean {Union,Intersection,Difference}

impl<const N:usize> Grid<N>{
 pub fn new(origin:[f64;3], voxel_size:f64, background:[f64;N])->Result<Self,&'static str>{
 if !voxel_size.is_finite() || voxel_size<=0. || !origin.iter().chain(&background).all(|x|x.is_finite()){return Err("invalid transform or background");}
 Ok(Self{values:BTreeMap::new(),background,origin,voxel_size})
 }
 pub fn world(&self,p:Index)->[f64;3]{std::array::from_fn(|i|self.origin[i]+self.voxel_size*p[i] as f64)}
 pub fn get(&self,p:Index)->[f64;N]{self.values.get(&p).copied().unwrap_or(self.background)}
 fn neighbor(&self,mut p:Index,axis:usize,step:i32)->[f64;N]{
 let Some(v)=p[axis].checked_add(step) else{return self.background};
 p[axis]=v; self.get(p)
 }
 pub fn map<const M:usize>(&self,background:[f64;M],f:impl Fn(Index,[f64;N])->[f64;M])->Grid<M>{
 Grid{origin:self.origin,voxel_size:self.voxel_size,background,values:self.values.iter().map(|(&p,&v)|(p,f(p,v))).collect()}
 }
 pub fn sample(&self,world:[f64;3])->[f64;N]{
 let t:[f64;3]=std::array::from_fn(|i|(world[i]-self.origin[i])/self.voxel_size);
 if t.iter().any(|&v| !(i32::MIN as f64-1. ..i32::MAX as f64+1.).contains(&v)){return self.background;}
 let mut acc=[0.;N];
 for mask in 0..8{
 let mut w=1.;
 let mut p=[0;3];
 let mut inside=true;
 for i in 0..3{
 let lo=t[i].floor();
 let upper=(mask>>i)&1;
 let frac=t[i]-lo;
 w*=if upper==1 {frac}else{1.-frac};
 let x=lo+upper as f64;
 inside &= x>=i32::MIN as f64 && x<=i32::MAX as f64;
 p[i]=x as i32;
 }
 let v=if inside{self.get(p)}else{self.background};
 for j in 0..N{acc[j]+=w*v[j];}
 }
 acc
 }
 fn derivative(&self,p:Index,i:usize)->[f64;N]{
 let (a,b)=(self.neighbor(p,i,1),self.neighbor(p,i,-1));
 std::array::from_fn(|j|(a[j]-b[j])/(2.*self.voxel_size))
 }
 pub fn laplacian(&self)->Self{
 self.map([0.;N],|p,v|{
 let mut y=[0.;N];
 for i in 0..3{
 let (a,b)=(self.neighbor(p,i,1),self.neighbor(p,i,-1));
 for j in 0..N{y[j]+=(a[j]+b[j]-2.*v[j])/self.voxel_size.powi(2);}
 }
 y
 })
 }
 /// Semi-Lagrangian midpoint backtrace, fixed output topology.
 pub fn advect(&self,velocity:&VectorGrid,dt:f64)->Result<Self,&'static str>{
 if !dt.is_finite(){return Err("invalid time step");}
 Ok(self.map(self.background,|p,_|{
 let x=self.world(p);
 let v=velocity.sample(x);
 let mid=velocity.sample(std::array::from_fn(|i| x[i]-0.5*dt*v[i]));
 self.sample(std::array::from_fn(|i|x[i]-dt*mid[i]))
 }))
 }
}
impl ScalarGrid{
 pub fn gradient(&self)->VectorGrid{self.map([0.;3],|p,_|std::array::from_fn(|i|self.derivative(p,i)[0]))}
 /// Positive distance expands the negative region.
 pub fn offset(&self,d:f64)->Self{self.map([self.background[0]-d],|_,[v]|[v-d])}
 /// Polynomial smooth min/max for a rounded CSG junction. Does not redistance.
 pub fn boolean(&self,b:&Self,op:Boolean,fillet:f64)->Result<Self,&'static str>{
 if self.origin!=b.origin || self.voxel_size!=b.voxel_size{return Err("grid transforms differ");}
 if !fillet.is_finite() || fillet<0.{return Err("invalid fillet radius");}
 let combine=|[x]:[f64;1],[y]:[f64;1]|{
 let (a,b,s)=match op{Boolean::Union=>(x,y,1.),Boolean::Intersection=>(-x,-y,-1.),Boolean::Difference=>(-x,y,-1.)};
 let h=if fillet>0.{(1.-(a-b).abs()/fillet).max(0.)}else{0.};
 [s*(a.min(b)-fillet*h*h*0.25)]
 };
 let mut out=self.map(combine(self.background,b.background),|p,v|combine(v,b.get(p)));
 for (&p,&v) in &b.values{out.values.entry(p).or_insert_with(||combine(self.background,v));}
 Ok(out)
 }
}
impl VectorGrid{
 pub fn divergence(&self)->ScalarGrid{self.map([0.],|p,_|[(0..3).map(|i|self.derivative(p,i)[i]).sum()])}
 pub fn curl(&self)->Self{self.map([0.;3],|p,_|{
 let [x,y,z]=[0,1,2].map(|i|self.derivative(p,i));
 [y[2]-z[1],z[0]-x[2],x[1]-y[0]]
 })}
}
#[cfg(test)]
mod tests{
use super::*;
#[test]
fn calculus(){
 let mut g=ScalarGrid::new([0.;3],0.5,[9.]).unwrap();
 for i in -2..=2{for j in -2..=2{for k in -2..=2{
 g.values.insert([i,j,k],[(i*i+j*j+k*k) as f64*0.25]);
 }}}
 assert_eq!(g.gradient().get([1,0,0]),[1.,0.,0.]);
 assert_eq!(g.laplacian().get([0;3]),[6.]);
 let v=g.map([0.;3],|[i,j,k],_|[-0.5*j as f64,0.5*i as f64,k as f64]);
 assert_eq!(v.curl().get([0;3]),[0.,0.,2.]);
 assert_eq!(v.divergence().get([0;3]),[2.]);
 let wind=VectorGrid::new([0.;3],1.,[1.,0.,0.]).unwrap();
 assert_eq!(g.advect(&wind,0.5).unwrap().get([1,0,0]),[0.]);
 assert_eq!(g.boolean(&g.offset(1.),Boolean::Difference,0.).unwrap().get([0;3]),[1.]);
 assert_eq!(g.boolean(&g,Boolean::Union,1.).unwrap().get([0;3]),[-0.25]);
}
}

#[path="codex_window.rs"]
pub mod codex_window;
