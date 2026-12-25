//! Conservative scalar transport + projected MAC buoyant flow for fog/fire caches.
//! Single-resolution CPU model; not Mantaflow's noise, combustion and adaptive domain parity.
use super::mac::{MacGrid,Cell,ProjectionReport};
use super::SmokeGrid;
use aether_core::AetherError;
use serde::{Deserialize,Serialize};
fn bad(s:&str)->AetherError{AetherError::InvalidInput(format!("gas: {s}"))}
type C=[usize;3];
fn index(d:C,c:C)->usize{(c[2]*d[1]+c[1])*d[0]+c[0]}
fn coord(d:C,i:usize)->C{[i%d[0],(i/d[0])%d[1],i/(d[0]*d[1])]}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct GasFire{
    pub grid:MacGrid,pub density:Vec<f64>,pub temperature:Vec<f64>,pub fuel:Vec<f64>,pub frame:u64
}
#[derive(Clone,Copy,Debug,Serialize,Deserialize)]
pub struct GasSettings{pub dt:f64,pub density_buoyancy:f64,pub thermal_buoyancy:f64,pub cooling:f64,pub dissipation:f64,pub burn_rate:f64,pub ignition:f64,pub heat_release:f64,pub smoke_yield:f64,pub iterations:usize}
impl Default for GasSettings{fn default()->Self{Self{dt:1./24.,density_buoyancy:-0.1,thermal_buoyancy:0.5,cooling:0.1,dissipation:0.05,burn_rate:3.,ignition:0.5,heat_release:4.,smoke_yield:0.75,iterations:400}}}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct GasReport{pub projection:ProjectionReport,pub smoke_mass_before:f64,pub smoke_mass_after:f64,pub fuel_burned:f64}
impl GasFire{
    pub fn new(mut grid:MacGrid)->Result<Self,AetherError>{
        if !grid.valid(){return Err(bad("invalid grid"))}let d=grid.dims();let n=d.iter().product::<usize>();for i in 0..n{let c=coord(d,i);if grid.cell(c)!=Some(Cell::Solid){grid.set_cell(c,Cell::Liquid)?;}}
        Ok(Self{grid,density:vec![0.;n],temperature:vec![0.;n],fuel:vec![0.;n],frame:0})
    }
    pub fn inject(&mut self,c:C,density:f64,heat:f64,fuel:f64)->Result<(),AetherError>{
        if self.grid.cell(c)!=Some(Cell::Liquid)||[density,heat,fuel].iter().any(|x|!x.is_finite()||*x<0.){return Err(bad("source"))}
        let i=index(self.grid.dims(),c);
        if i>=self.density.len()||i>=self.temperature.len()||i>=self.fuel.len(){return Err(bad("invalid buffer"))}
        let next=[self.density[i]+density,self.temperature[i]+heat,self.fuel[i]+fuel];
        if next.iter().any(|x|!x.is_finite()){return Err(bad("source overflow"))}
        self.density[i]=next[0];self.temperature[i]=next[1];self.fuel[i]=next[2];Ok(())
    }
    pub fn step(&mut self,s:GasSettings)->Result<GasReport,AetherError>{
        if !self.grid.valid(){return Err(bad("invalid grid"))}let d=self.grid.dims();let n=d.iter().try_fold(1usize,|x,&v|x.checked_mul(v)).ok_or_else(||bad("dimensions"))?;let h=self.grid.voxel_size();
        if self.grid.dims().iter().any(|&v|v<2)||n>262144||!h.is_finite()||h<=0.||!s.dt.is_finite()||s.dt<=0.||
            [s.cooling,s.dissipation,s.burn_rate,s.ignition,s.heat_release,s.smoke_yield].iter().any(|x|!x.is_finite()||*x<0.)||!s.thermal_buoyancy.is_finite()||!s.density_buoyancy.is_finite()||
            [&self.density,&self.temperature,&self.fuel].iter().any(|v|v.len()!=n||v.iter().any(|x|!x.is_finite()||*x<0.)){return Err(bad("invalid gas settings"))}
        let mut f=self.clone();let dt=s.dt;let mut burned=0.;
        let before=self.density.iter().sum::<f64>()*h.powi(3);
        for i in 0..n{let c=coord(d,i);if f.grid.cell(c)==Some(Cell::Solid){if f.fuel[i]!=0.||f.density[i]!=0.||f.temperature[i]!=0.{return Err(bad("scalar inside obstacle"))}continue}
            // React before advection; reaction is limited by fuel inventory.
            if f.temperature[i]>=s.ignition{let b=f.fuel[i]*(1.-(-s.burn_rate*dt).exp());f.fuel[i]-=b;burned+=b;f.temperature[i]+=b*s.heat_release;f.density[i]+=b*s.smoke_yield;}
            f.density[i]*=(-s.dissipation*dt).exp();f.temperature[i]*=(-s.cooling*dt).exp();
        }
        f.grid.advect_velocity(dt)?;
        for z in 1..d[2]{for y in 0..d[1]{for x in 0..d[0]{let lo=[x,y,z-1];let hi=[x,y,z];
            if f.grid.cell(lo)!=Some(Cell::Solid)&&f.grid.cell(hi)!=Some(Cell::Solid){
                let a=index(d,lo);let b=index(d,hi);let force=(f.temperature[a]+f.temperature[b])*0.5*s.thermal_buoyancy+(f.density[a]+f.density[b])*0.5*s.density_buoyancy;
                f.grid.set_face(2,hi,f.grid.face(2,hi).ok_or_else(||bad("face"))?+dt*force)?;
            }
        }}}
        let projection=f.grid.project(dt,s.iterations,1e-8)?;
        // Conservative limited forward splat from centers. Renormalize clear destinations
        // and reject/retain paths touching static obstacles rather than losing mass.
        let mut out=[vec![0.;n],vec![0.;n],vec![0.;n]];
        for i in 0..n{let c=coord(d,i);let source=[f.density[i],f.temperature[i],f.fuel[i]];
            if source==[0.;3]{continue}
            let p=c.map(|x|(x as f64+0.5)*h);let v=f.grid.velocity_at(p)?;
            // Split the scalar update externally at a stable CFL. No silent clamp of large motions.
            if v.iter().any(|x|x.abs()*dt/h>0.5){return Err(bad("gas scalar CFL exceeded; reduce dt"))}
            let q: [f64;3]=std::array::from_fn(|a|((p[a]+dt*v[a])/h-0.5).clamp(0.,(d[a]-1) as f64));let a=q.map(|x|x.floor() as usize);let t:[f64;3]=std::array::from_fn(|k|q[k]-a[k] as f64);
            let mut taps=vec![];let mut total=0.;
            for j in 0..8{let b=std::array::from_fn(|k|(a[k]+((j>>k)&1)).min(d[k]-1));
                if f.grid.cell(b)==Some(Cell::Solid){continue}
                // Exclude diagonal paths skimming through a solid: require every face-neighbor
                // between source and destination to be free in this sub-voxel splat.
                if (0..3).any(|k|{let mut step=c;step[k]=b[k];f.grid.cell(step)==Some(Cell::Solid)}){continue}
                let w=(0..3).map(|k|if (j>>k)&1==1{t[k]}else{1.-t[k]}).product::<f64>();if w>0.{taps.push((index(d,b),w));total+=w;}
            }
            if total<=0.{taps.push((i,1.));total=1.}
            for (j,w) in taps{for k in 0..3{out[k][j]+=source[k]*w/total}}
        }
        let [density,temperature,fuel]=out;if density.iter().chain(&temperature).chain(&fuel).any(|x|!x.is_finite()){return Err(bad("nonfinite scalar"))}
        let after=density.iter().sum::<f64>()*h.powi(3);
        f.density=density;f.temperature=temperature;f.fuel=fuel;f.frame=f.frame.checked_add(1).ok_or_else(||bad("frame overflow"))?;*self=f;
        Ok(GasReport{projection,smoke_mass_before:before,smoke_mass_after:after,fuel_burned:burned*h.powi(3)})
    }
}
impl SmokeGrid{
    /// Opt-in projected upgrade of the legacy collocated smoke solver. Convert its
    /// cell-center velocities to MAC faces, preserving all scalar cells.
    pub fn into_projected(&self)->Result<GasFire,AetherError>{
        let d=[self.nx,self.ny,self.nz];let g=MacGrid::new(d,self.voxel_size)?;
        let n=d.iter().product::<usize>();if self.density.len()!=n||self.temperature.len()!=n||self.velocity.len()!=n||self.has_invalid_values()||self.density.iter().chain(&self.temperature).any(|x|*x<0.){return Err(bad("legacy smoke state"))}
        let mut f=GasFire::new(g)?;f.density=self.density.iter().map(|&x|x as f64).collect();f.temperature=self.temperature.iter().map(|&x|x as f64).collect();
        for a in 0..3{for i in 0..n{let hi=coord(d,i);if hi[a]==0{continue}let mut lo=hi;lo[a]-=1;let v=(self.velocity[index(d,lo)][a] as f64+self.velocity[i][a] as f64)*0.5;f.grid.set_face(a,hi,v)?}}
        Ok(f)
    }
}
