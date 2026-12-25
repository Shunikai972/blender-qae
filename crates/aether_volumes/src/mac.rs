//! Bounded CPU staggered MAC grid, conjugate-gradient pressure projection and FLIP/PIC.
//! Native numerical solver, inspired by Mantaflow's open-surface pressure and FLIP transfers.
//! Not a bitwise reproduction of Mantaflow's full plugin stack.
use serde::{Deserialize,Serialize};
use aether_core::AetherError;
const LIMIT:usize=262_144;
fn bad(s:&str)->AetherError{AetherError::InvalidInput(format!("MAC: {s}"))}
type C=[usize;3];
type V=[f64;3];
fn add(a:V,b:V)->V{std::array::from_fn(|i|a[i]+b[i])}
fn sub(a:V,b:V)->V{std::array::from_fn(|i|a[i]-b[i])}
fn mul(a:V,k:f64)->V{a.map(|x|x*k)}
fn idx(d:C,c:C)->usize{(c[2]*d[1]+c[1])*d[0]+c[0]}
fn coord(d:C,i:usize)->C{[i%d[0],(i/d[0])%d[1],i/(d[0]*d[1])]}
fn finite(v:V)->bool{v.iter().all(|x|x.is_finite())}
#[derive(Clone,Copy,Debug,PartialEq,Eq,Serialize,Deserialize)]
pub enum Cell { Air,Liquid,Solid }
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct MacGrid{d:C,h:f64,cells:Vec<Cell>,faces:[Vec<f64>;3]}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct ProjectionReport{pub cells:usize,pub iterations:usize,pub divergence_before:f64,pub divergence_after:f64,pub residual:f64}
impl MacGrid{
    pub fn new(d:C,h:f64)->Result<Self,AetherError>{
        let n=d.iter().try_fold(1usize,|x,&v|x.checked_mul(v)).ok_or_else(||bad("dimensions overflow"))?;
        if d.iter().any(|&v|v<2)||n>LIMIT||!h.is_finite()||h<=0.{return Err(bad("dimensions or voxel size"))}
        let faces=std::array::from_fn(|a|{let mut f=d;f[a]+=1;vec![0.;f.iter().product()]});
        Ok(Self{d,h,cells:vec![Cell::Air;n],faces})
    }
    pub fn dims(&self)->C{self.d}
    pub fn voxel_size(&self)->f64{self.h}
    fn fd(&self,a:usize)->C{let mut d=self.d;d[a]+=1;d}
    pub(crate) fn valid(&self)->bool{Self::new_shape(self.d,self.h).is_some_and(|n|self.cells.len()==n)&&self.faces.iter().enumerate().all(|(a,f)|self.fd(a).iter().product::<usize>()==f.len()&&f.iter().all(|x|x.is_finite()))}
    fn new_shape(d:C,h:f64)->Option<usize>{let n=d.iter().try_fold(1usize,|a,&b|a.checked_mul(b))?;(d.iter().all(|&x|x>=2)&&n<=LIMIT&&h.is_finite()&&h>0.).then_some(n)}
    fn in_bounds(&self,c:C)->bool{(0..3).all(|a|c[a]<self.d[a])}
    pub fn cell(&self,c:C)->Option<Cell>{self.in_bounds(c).then(||self.cells[idx(self.d,c)])}
    pub fn set_cell(&mut self,c:C,state:Cell)->Result<(),AetherError>{if !self.in_bounds(c){return Err(bad("cell out of range"))}self.cells[idx(self.d,c)]=state;Ok(())}
    pub fn face(&self,a:usize,c:C)->Option<f64>{if a>=3{return None}let d=self.fd(a);(0..3).all(|i|c[i]<d[i]).then(||self.faces[a][idx(d,c)])}
    pub fn set_face(&mut self,a:usize,c:C,v:f64)->Result<(),AetherError>{if a>=3||!v.is_finite(){return Err(bad("face value"))}let d=self.fd(a);if !(0..3).all(|i|c[i]<d[i]){return Err(bad("face out of range"))}self.faces[a][idx(d,c)]=v;Ok(())}
    fn neighbors(&self,a:usize,c:C)->[Option<usize>;2]{
        let mut l=c;let left=if c[a]>0{l[a]-=1;Some(idx(self.d,l))}else{None};
        let right=(c[a]<self.d[a]).then(||idx(self.d,c));[left,right]
    }
    fn state(&self,i:Option<usize>)->Cell{i.map_or(Cell::Solid,|i|self.cells[i])}
    fn blocked(&self,a:usize,c:C)->bool{self.neighbors(a,c).into_iter().any(|i|self.state(i)==Cell::Solid)}
    fn enforce_walls(&mut self){for a in 0..3{let d=self.fd(a);for i in 0..self.faces[a].len(){if self.blocked(a,coord(d,i)){self.faces[a][i]=0.}}}}
    /// RMS divergence over liquid cells in SI units.
    fn divergence(&self,c:C)->f64{let mut sum=0.;for a in 0..3{let mut r=c;r[a]+=1;sum+=(self.faces[a][idx(self.fd(a),r)]-self.faces[a][idx(self.fd(a),c)])/self.h;}sum}
    fn face_position(&self,a:usize,c:C)->V{std::array::from_fn(|i|(c[i] as f64+if a==i{0.}else{0.5})*self.h)}
    fn taps(&self,a:usize,p:V)->[(usize,f64);8]{
        let d=self.fd(a);let g:V=std::array::from_fn(|i|(p[i]/self.h-if a==i{0.}else{0.5}).clamp(0.,(d[i]-1) as f64));
        let base=g.map(|v|v.floor() as usize);let t:V=std::array::from_fn(|i|g[i]-base[i] as f64);
        std::array::from_fn(|s|{let c=std::array::from_fn(|i|(base[i]+((s>>i)&1)).min(d[i]-1));let w=(0..3).map(|i|if (s>>i)&1==1{t[i]}else{1.-t[i]}).product();(idx(d,c),w)})
    }
    fn sample_unchecked(&self,p:V)->V{std::array::from_fn(|a|self.taps(a,p).iter().map(|&(i,w)|self.faces[a][i]*w).sum())}
    pub fn velocity_at(&self,p:V)->Result<V,AetherError>{if !finite(p){return Err(bad("nonfinite coordinate"))}Ok(self.sample_unchecked(p))}
    fn neighbor_cells(&self,c:C)->[Option<usize>;6]{std::array::from_fn(|k|{let a=k/2;let mut q=c;if k%2==0{if q[a]==0{return None}q[a]-=1}else{q[a]+=1;if q[a]==self.d[a]{return None}}Some(idx(self.d,q))})}
    /// Pressure solves A p = -(h²/dt) div, A=degree-liquid-neighbor.
    /// Closed connected components receive one pressure gauge; air is Dirichlet p=0.
    /// The report retains residual and physical divergence (no false success at iteration cap).
    pub fn project(&mut self,dt:f64,max_iter:usize,tol:f64)->Result<ProjectionReport,AetherError>{
        if !self.valid()||!dt.is_finite()||dt<=0.||!(1..=2000).contains(&max_iter)||!tol.is_finite()||tol<=0.{return Err(bad("invalid projection settings"))}
        let mut stage=self.clone();stage.enforce_walls();
        let n=stage.cells.len();let liq:Vec<usize>=(0..n).filter(|&i|stage.cells[i]==Cell::Liquid).collect();
        let mut gauge=vec![false;n];let mut visited=vec![false;n];let mut diagonal=vec![0.;n];let mut links=vec![[None;6];n];
        for &i in &liq{links[i]=stage.neighbor_cells(coord(stage.d,i));diagonal[i]=links[i].iter().filter(|&&j|stage.state(j)!=Cell::Solid).count() as f64;}
        for &i in &liq{if visited[i]{continue}let mut stack=vec![i];visited[i]=true;let mut open=false;
            while let Some(k)=stack.pop(){for j in links[k].into_iter().flatten(){match stage.cells[j]{Cell::Air=>open=true,Cell::Liquid if !visited[j]=>{visited[j]=true;stack.push(j)},_=>{}}}}
            if !open{gauge[i]=true;}
        }
        let rms=|f:&dyn Fn(usize)->f64| (liq.iter().map(|&i|f(i).powi(2)).sum::<f64>()/(liq.len().max(1) as f64)).sqrt();
        let before=rms(&|i|stage.divergence(coord(stage.d,i)));
        let mut r=vec![0.;n];for &i in &liq{if !gauge[i]{r[i]=-stage.h*stage.h/dt*stage.divergence(coord(stage.d,i));}}
        let mut p=vec![0.;n];let mut z=vec![0.;n];let mut q=vec![0.;n];let mut ap=vec![0.;n];
        for &i in &liq{if !gauge[i]{z[i]=r[i]/diagonal[i];q[i]=z[i]}}
        let inner=|a:&[f64],b:&[f64]|liq.iter().map(|&i|a[i]*b[i]).sum::<f64>();
        let mut rz=inner(&r,&z);let target=tol*tol*liq.len().max(1) as f64;let mut iter=0;
        while inner(&r,&r)>target&&iter<max_iter{
            for &i in &liq{if !gauge[i]{ap[i]=diagonal[i]*q[i]-links[i].iter().flatten().filter(|&&j|stage.cells[j]==Cell::Liquid&&!gauge[j]).map(|&j|q[j]).sum::<f64>();}}
            let denom=inner(&q,&ap);if denom<=0.||!denom.is_finite()||!rz.is_finite(){return Err(bad("pressure breakdown"))}
            let alpha=rz/denom;for &i in &liq{p[i]+=alpha*q[i];r[i]-=alpha*ap[i];if !gauge[i]{z[i]=r[i]/diagonal[i]}}
            let next=inner(&r,&z);if next==0.{iter+=1;break}let beta=next/rz;
            for &i in &liq{q[i]=z[i]+beta*q[i]}rz=next;iter+=1;
        }
        for a in 0..3{let d=stage.fd(a);for i in 0..stage.faces[a].len(){let c=coord(d,i);let [l,r]=stage.neighbors(a,c);let states=[stage.state(l),stage.state(r)];
            if !states.contains(&Cell::Solid)&&states.contains(&Cell::Liquid){stage.faces[a][i]-=dt/stage.h*(r.map_or(0.,|j|p[j])-l.map_or(0.,|j|p[j]));}
        }}
        let after=rms(&|i|stage.divergence(coord(stage.d,i)));let residual=rms(&|i|r[i]);
        if !stage.valid()||![before,after,residual].iter().all(|v|v.is_finite()){return Err(bad("nonfinite projection result"))}
        *self=stage;Ok(ProjectionReport{cells:liq.len(),iterations:iter,divergence_before:before,divergence_after:after,residual})
    }
    fn occupied_cell(&self,p:V)->Option<C>{if !finite(p)||(0..3).any(|a|p[a]<0.||p[a]>=self.d[a] as f64*self.h){return None}let c=p.map(|x|(x/self.h).floor() as usize);self.in_bounds(c).then_some(c)}
    fn valid_particle(&self,p:V)->bool{self.occupied_cell(p).is_some_and(|c|self.cell(c)!=Some(Cell::Solid))}
    fn extrapolate(&mut self,mut known:[Vec<bool>;3],layers:usize){
        for a in 0..3{let d=self.fd(a);for i in 0..self.faces[a].len(){if !known[a][i]{self.faces[a][i]=0.;}}for _ in 0..layers{let prev=known[a].clone();let old=self.faces[a].clone();
            for i in 0..old.len(){if prev[i]{continue}let c=coord(d,i);if self.blocked(a,c){continue}
                let mut sum=0.;let mut count=0;for k in 0..6{let b=k/2;let mut r=c;if k%2==0{if r[b]==0{continue}r[b]-=1}else{r[b]+=1;if r[b]>=d[b]{continue}}
                    let j=idx(d,r);if prev[j]{sum+=old[j];count+=1;}}
                if count>0{self.faces[a][i]=sum/count as f64;known[a][i]=true;}
            }
        }}self.enforce_walls();
    }
    /// Backtrace face velocities with midpoint sampling (semi-Lagrangian).
    /// Solid walls are enforced; intended for gas flow, not FLIP grid transfer.
    pub fn advect_velocity(&mut self,dt:f64)->Result<(),AetherError>{
        if !self.valid()||!dt.is_finite()||dt<0.{return Err(bad("invalid advection"))}
        let mut next=self.clone();for a in 0..3{let d=self.fd(a);for i in 0..self.faces[a].len(){let c=coord(d,i);if self.blocked(a,c){next.faces[a][i]=0.;continue}
                let p=self.face_position(a,c);let mid=sub(p,mul(self.sample_unchecked(p),0.5*dt));let q=sub(p,mul(self.sample_unchecked(mid),dt));
                if !finite(q){return Err(bad("nonfinite backtrace"))}
                // Do not sample through solid cells. Clamp to last clear point on the traced segment.
                let q=self.clip_segment(p,q);next.faces[a][i]=self.sample_unchecked(q)[a];
        }}*self=next;Ok(())
    }
    fn clip_segment(&self,p:V,q:V)->V{
        let delta=sub(q,p);let n=((delta.iter().map(|x|x.abs()).fold(0.,f64::max)/self.h)*4.).ceil().clamp(1.,4096.) as usize;
        let mut last=p;for i in 1..=n{let next=add(p,mul(delta,i as f64/n as f64));if !self.valid_particle(next){break}last=next;}last
    }
}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct LiquidParticle{pub position:V,pub velocity:V,pub id:u64}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct FlipLiquid{pub grid:MacGrid,pub particles:Vec<LiquidParticle>,pub frame:u64}
#[derive(Clone,Copy,Debug,Serialize,Deserialize)]
pub struct FlipSettings{pub dt:f64,pub gravity:V,pub flip_ratio:f64,pub cfl:f64,pub max_substeps:usize,pub pressure_iterations:usize,pub pressure_tolerance:f64}
impl Default for FlipSettings{fn default()->Self{Self{dt:1./24.,gravity:[0.,0.,-9.81],flip_ratio:0.95,cfl:0.4,max_substeps:64,pressure_iterations:400,pressure_tolerance:1e-8}}}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct FlipReport{pub substeps:usize,pub particle_count:usize,pub occupied_cells:usize,pub divergence_before_max:f64,pub divergence_after_max:f64,pub contacts:usize}
impl FlipLiquid{
    pub fn new(grid:MacGrid)->Self{Self{grid,particles:vec![],frame:0}}
    pub fn add_particle(&mut self,p:LiquidParticle)->Result<(),AetherError>{
        if self.particles.len()>=4*LIMIT||!self.grid.valid_particle(p.position)||!finite(p.velocity)||self.particles.iter().any(|q|q.id==p.id){return Err(bad("particle invalid or duplicate ID"))}
        self.particles.push(p);Ok(())
    }
    fn transfer(&mut self)->[Vec<bool>;3]{
        for c in &mut self.grid.cells{if *c!=Cell::Solid{*c=Cell::Air;}}
        for p in &self.particles{if let Some(c)=self.grid.occupied_cell(p.position){let i=idx(self.grid.d,c);if self.grid.cells[i]!=Cell::Solid{self.grid.cells[i]=Cell::Liquid}}}
        let mut known=std::array::from_fn(|a|vec![false;self.grid.faces[a].len()]);
        for a in 0..3{let mut mass=vec![0.;self.grid.faces[a].len()];self.grid.faces[a].fill(0.);let d=self.grid.fd(a);
            for p in &self.particles{for (i,w) in self.grid.taps(a,p.position){if w<=0.||self.grid.blocked(a,coord(d,i)){continue}mass[i]+=w;self.grid.faces[a][i]+=w*p.velocity[a]}}
            for (i,&w) in mass.iter().enumerate(){if w>1e-14{self.grid.faces[a][i]/=w;known[a][i]=true;}}
        }known
    }
    /// Transactional frame. If adaptive CFL step budget or pressure finite checks fail,
    /// the pre-frame fluid and particles remain unchanged.
    pub fn step(&mut self,s:FlipSettings)->Result<FlipReport,AetherError>{
        use std::collections::BTreeSet;
        if !self.grid.valid()||!finite(s.gravity)||!s.dt.is_finite()||s.dt<=0.||!(0.01..=0.5).contains(&s.cfl)||!(0.0..=1.).contains(&s.flip_ratio)||!(1..=512).contains(&s.max_substeps)||
            self.particles.len()>4*LIMIT||self.particles.iter().any(|p|!finite(p.velocity)||!self.grid.valid_particle(p.position))||
            self.particles.iter().map(|p|p.id).collect::<BTreeSet<_>>().len()!=self.particles.len(){return Err(bad("invalid FLIP state/settings"))}
        let mut stage=self.clone();let mut report=FlipReport{substeps:0,particle_count:self.particles.len(),occupied_cells:0,divergence_before_max:0.,divergence_after_max:0.,contacts:0};
        let mut remaining=s.dt;
        while remaining>s.dt*1e-12{
            if report.substeps>=s.max_substeps{return Err(bad("CFL budget exceeded"))}
            let vmax=stage.particles.iter().flat_map(|p|p.velocity).map(f64::abs).fold(0.,f64::max);
            let gmax=s.gravity.into_iter().map(f64::abs).fold(0.,f64::max);
            let dt=remaining.min(s.cfl*stage.grid.h/(vmax+gmax*remaining).max(1e-12));if dt<=0.||!dt.is_finite(){return Err(bad("invalid CFL increment"))}
            let known=stage.transfer();stage.grid.extrapolate(known.clone(),3);let old=stage.grid.clone();
            for a in 0..3{let d=stage.grid.fd(a);for i in 0..stage.grid.faces[a].len(){let c=coord(d,i);if !stage.grid.blocked(a,c)&&stage.grid.neighbors(a,c).iter().any(|&j|stage.grid.state(j)==Cell::Liquid){stage.grid.faces[a][i]+=s.gravity[a]*dt}}}
            let rep=stage.grid.project(dt,s.pressure_iterations,s.pressure_tolerance)?;
            report.occupied_cells=rep.cells;report.divergence_before_max=report.divergence_before_max.max(rep.divergence_before);report.divergence_after_max=report.divergence_after_max.max(rep.divergence_after);
            // Re-extrapolate projected liquid-adjacent velocities rather than stale air samples.
            let projected_known=std::array::from_fn(|a|{let d=stage.grid.fd(a);(0..stage.grid.faces[a].len()).map(|i|{let c=coord(d,i);!stage.grid.blocked(a,c)&&stage.grid.neighbors(a,c).iter().any(|&j|stage.grid.state(j)==Cell::Liquid)}).collect()});
            stage.grid.extrapolate(projected_known,3);
            // Bound displacement by CFL even if the pressure correction increased local velocity.
            let grid_max=stage.grid.faces.iter().flatten().map(|v|v.abs()).fold(0.,f64::max);
            if grid_max*dt>stage.grid.h*0.5*(1.+1e-10){
                // Changing dt after projection would re-scale external gravity inconsistently. Fail transactionally.
                return Err(bad("projected speed exceeded half-voxel CFL; lower requested CFL"));
            }
            for p in &mut stage.particles{
                let pic=stage.grid.sample_unchecked(p.position);let delta=sub(pic,old.sample_unchecked(p.position));
                p.velocity=add(mul(pic,1.-s.flip_ratio),mul(add(p.velocity,delta),s.flip_ratio));
                let adv=stage.grid.sample_unchecked(add(p.position,mul(pic,dt*0.5)));
                // Split-axis voxel collision, a bounded substep; particle coordinates never enter a solid.
                for a in 0..3{let mut q=p.position;q[a]+=adv[a]*dt;
                    if stage.grid.valid_particle(q){p.position=q}else{p.velocity[a]=0.;report.contacts+=1;}}
                if !finite(p.velocity)||!stage.grid.valid_particle(p.position){return Err(bad("nonfinite particle"))}
            }
            remaining-=dt;report.substeps+=1;
        }
        stage.frame=stage.frame.checked_add(1).ok_or_else(||bad("frame overflow"))?;*self=stage;Ok(report)
    }
}
