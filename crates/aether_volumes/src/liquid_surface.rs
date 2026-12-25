//! Deterministic FLIP marker population maintenance and bounded union-of-spheres level set.
//! These are quality-focused approximations, not Mantaflow's narrow-band surface reconstruction.
use super::{mac::{FlipLiquid,Cell,LiquidParticle},SparseSdfGrid};
use aether_core::{AetherError,Certainty};
use std::collections::{BTreeMap,BTreeSet};
fn bad(s:&str)->AetherError{AetherError::InvalidInput(format!("FLIP markers: {s}"))}
#[derive(Clone,Debug)]
pub struct ReseedReport{pub before:usize,pub after:usize,pub wet_cells:usize,pub added:usize,pub removed:usize}
/// SplitMix64 for deterministic marker jitter; does not depend on map hash order.
fn next(r:&mut u64)->f64{
 *r=r.wrapping_add(0x9E3779B97F4A7C15);let mut z=*r;z=(z^(z>>30)).wrapping_mul(0xBF58476D1CE4E5B9);z=(z^(z>>27)).wrapping_mul(0x94D049BB133111EB);((z^(z>>31))>>11) as f64/(1u64<<53) as f64
}
fn cell(d:[usize;3],h:f64,p:[f64;3])->Option<[usize;3]>{if (0..3).any(|a|!p[a].is_finite()||p[a]<0.||p[a]>=d[a] as f64*h){return None}Some(p.map(|x|(x/h).floor() as usize))}
impl FlipLiquid{
    /// Keep a bounded, deterministic population of integration markers in each
    /// already occupied liquid cell. Empty cells are not fabricated by reseeding.
    /// Marker count is not physical mass. Preserve actual marker IDs when retained.
    pub fn reseed_markers(&mut self,minimum:usize,maximum:usize,seed:u64)->Result<ReseedReport,AetherError>{
        if !self.grid.valid()||minimum==0||minimum>maximum||maximum>64||self.particles.len()>1_048_576{return Err(bad("settings"))}
        let mut groups=BTreeMap::<[usize;3],Vec<LiquidParticle>>::new();
        let mut ids=BTreeSet::new();let d=self.grid.dims();let h=self.grid.voxel_size();
        for p in &self.particles{
            if !ids.insert(p.id)||p.velocity.iter().any(|v|!v.is_finite()){return Err(bad("invalid marker ID or velocity"))}
            let c=cell(d,h,p.position).ok_or_else(||bad("particle outside domain"))?;
            if self.grid.cell(c)==Some(Cell::Solid){return Err(bad("particle inside solid"))}groups.entry(c).or_default().push(p.clone());
        }
        let count=groups.values().try_fold(0usize,|x,g|x.checked_add(g.len().clamp(minimum,maximum))).ok_or_else(||bad("count overflow"))?;
        if count>1_048_576{return Err(bad("marker budget"))}
        let mut new=Vec::with_capacity(count);let mut max_id=ids.iter().next_back().copied().unwrap_or(0);let mut rng=seed;
        let mut report=ReseedReport{before:self.particles.len(),after:count,wet_cells:groups.len(),added:0,removed:0};
        for (c,mut group) in groups{group.sort_by_key(|p|p.id);
            if group.len()>maximum{report.removed+=group.len()-maximum;group.truncate(maximum)}
            while group.len()<minimum{
                max_id=max_id.checked_add(1).ok_or_else(||bad("ID exhausted"))?;
                let p=std::array::from_fn(|a|(c[a] as f64+0.125+0.75*next(&mut rng))*h);
                group.push(LiquidParticle{position:p,velocity:self.grid.velocity_at(p)?,id:max_id});report.added+=1;
            }new.extend(group);
        }
        new.sort_by_key(|p|p.id);self.particles=new;Ok(report)
    }
    /// Build a padded finite band by minimum of particle sphere SDFs. No dense
    /// allocation larger than budget; resulting surface is an approximation.
    pub fn marker_sdf(&self,radius:f64)->Result<SparseSdfGrid,AetherError>{
        if !self.grid.valid()||!radius.is_finite()||radius<=0.||radius>3.*self.grid.voxel_size(){return Err(bad("radius"))}
        let h=self.grid.voxel_size();let pad=(radius/h).ceil() as usize+2;
        let d=self.grid.dims().map(|n|n+2*pad+1);let n=d.iter().try_fold(1usize,|x,&v|x.checked_mul(v)).ok_or_else(||bad("dimensions"))?;
        if n>1_048_576{return Err(bad("surface grid budget"))}
        let range=(radius/h+2.).ceil() as usize;let budget=self.particles.len().checked_mul((2*range+1).pow(3)).ok_or_else(||bad("splat budget"))?;
        if budget>20_000_000{return Err(bad("splat budget"))}
        let origin=[-(pad as f64)*h;3];let bg=(2.*h) as f32;let mut values=BTreeMap::new();
        for z in 0..d[2]{for y in 0..d[1]{for x in 0..d[0]{values.insert((x,y,z),bg);}}}
        let gd=self.grid.dims();
        for part in &self.particles{
            if cell(gd,h,part.position).is_none(){return Err(bad("marker position"))}
            let c=part.position.map(|x|(x/h+pad as f64).floor() as usize);
            for z in c[2].saturating_sub(range)..=(c[2]+range).min(d[2]-1){
                for y in c[1].saturating_sub(range)..=(c[1]+range).min(d[1]-1){
                    for x in c[0].saturating_sub(range)..=(c[0]+range).min(d[0]-1){
                        let p=[x,y,z].map(|i|i as f64*h+origin[0]);
                        if cell(gd,h,p).is_some_and(|c|self.grid.cell(c)==Some(Cell::Solid)){continue}
                        let dist=p.iter().zip(part.position).map(|(&a,b)|(a-b).powi(2)).sum::<f64>().sqrt()-radius;
                        let v=values.get_mut(&(x,y,z)).unwrap();*v=v.min(dist as f32);
                    }
                }
            }
        }
        Ok(SparseSdfGrid{voxel_size:h,origin,dims:d,values,sign_certainty:Certainty::Approximate})
    }
}
