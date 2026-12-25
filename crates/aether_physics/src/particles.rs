//! Deterministic area-weighted surface emission and bounded swept particle contacts.
use super::{ForceField,Particle,ParticleSystem};
use aether_core::AetherError;
use aether_geometry::{Bvh,Mesh,TopologyGraph};
use aether_math::Vec3;
use serde::{Deserialize,Serialize};
fn bad(s:&str)->AetherError{AetherError::InvalidInput(format!("particle: {s}"))}
fn finite(p:[f64;3])->bool{p.iter().all(|v|v.is_finite())}
#[derive(Clone,Debug)]
pub struct SurfaceEmitter{
    triangles:Vec<[Vec3;3]>,cumulative:Vec<f64>,total:f64
}
/// Fractional emission accumulator; store this along with ParticleSystem when resuming.
#[derive(Clone,Copy,Debug,Default,Serialize,Deserialize)]
pub struct EmissionClock{pub carry:f64,pub emitted:u64}
impl SurfaceEmitter{
    pub fn from_mesh(mesh:&Mesh)->Result<Self,AetherError>{
        if mesh.vertices.len()>262144||mesh.vertices.iter().copied().any(|p|!finite(p))||mesh.faces.iter().any(|f|f.vertices.iter().any(|&i|i as usize>=mesh.vertices.len())){return Err(bad("invalid surface"))}
        let mut triangles=vec![];let mut cumulative=vec![];let mut total=0.;
        for tri in mesh.triangulate().triangles{let t=mesh.triangle_positions(tri);let area=(t[1]-t[0]).cross(t[2]-t[0]).length()*0.5;
            if area<=1e-14{continue}total+=area;triangles.push(t);cumulative.push(total);}
        if !total.is_finite()||total<=0.{return Err(bad("no valid area"))}Ok(Self{triangles,cumulative,total})
    }
    /// Uniform point sampling per triangle area, normal-directed output speed.
    /// No vertex density bias; fractional count survives frame rate and checkpoints.
    pub fn emit(&self,ps:&mut ParticleSystem,clock:&mut EmissionClock,rate:f64,dt:f64,speed:f64,lifetime:f64)->Result<usize,AetherError>{
        if ![rate,dt,speed,lifetime,clock.carry].iter().all(|v|v.is_finite())||rate<0.||dt<0.||speed<0.||lifetime<=0.||!(0.0..1.).contains(&clock.carry){return Err(bad("emitter settings"))}
        let expected=rate*dt+clock.carry;if expected>1_000_000.||!expected.is_finite(){return Err(bad("emission allocation limit"))}let count=expected.floor() as usize;
        if ps.particles.len().checked_add(count).is_none_or(|n|n>1_000_000){return Err(bad("particle count limit"))}
        let emitted=clock.emitted.checked_add(count as u64).ok_or_else(||bad("emitted counter overflow"))?;
        for _ in 0..count{let pick=ps.next_f64()*self.total;let i=self.cumulative.partition_point(|&a|a<=pick).min(self.triangles.len()-1);let [a,b,c]=self.triangles[i];
            let u=ps.next_f64().sqrt();let v=ps.next_f64();let p=a*(1.-u)+b*(u*(1.-v))+c*(u*v);
            let normal=(b-a).cross(c-a).normalize();
            ps.particles.push(Particle{position:p.to_array(),velocity:(normal*speed).to_array(),age:0.,lifetime});
        }
        clock.carry=expected-count as f64;clock.emitted=emitted;Ok(count)
    }
}
#[derive(Clone,Copy,Debug)]
pub struct ParticleStepSettings{pub dt:f64,pub restitution:f64,pub radius:f64,pub friction:f64,pub substeps:usize}
impl Default for ParticleStepSettings{fn default()->Self{Self{dt:1./24.,restitution:0.4,radius:0.005,friction:0.05,substeps:2}}}
impl ParticleSystem{
    /// Semi-implicit velocity, exponential drag, swept plane and BVH contact.
    /// Lifetimes are clipped to the remaining step; expired particles are removed.
    pub fn step_swept(&mut self,s:ParticleStepSettings,forces:&[ForceField],collider:Option<&Mesh>)->Result<usize,AetherError>{
        if !s.dt.is_finite()||s.dt<=0.||!(1..=64).contains(&s.substeps)||!(0.0..=1.).contains(&s.restitution)||!(0.0..=1.).contains(&s.friction)||!s.radius.is_finite()||s.radius<=0.||
            !finite(self.gravity)||!self.drag.is_finite()||self.drag<0.||!self.ground_z.is_finite()||self.particles.len()>1_000_000||
            self.particles.iter().any(|p|!finite(p.position)||!finite(p.velocity)||!p.lifetime.is_finite()||p.lifetime<=0.||!p.age.is_finite()||p.age<0.){return Err(bad("invalid state/settings"))}
        if collider.is_some_and(|m|m.vertices.len()>262144||m.vertices.iter().copied().any(|v|!finite(v))||m.faces.iter().any(|f|f.vertices.iter().any(|&i|i as usize>=m.vertices.len()))){return Err(bad("invalid collider"))}
        let col=collider.map(|m|(m,Bvh::from_mesh(m),TopologyGraph::from_mesh(m).is_watertight_manifold()));
        let mut stage=self.clone();let g=Vec3::from_array(stage.gravity);let sub=s.dt/s.substeps as f64;let mut hits=0;
        for _ in 0..s.substeps{for p in &mut stage.particles{
            if p.age>=p.lifetime{continue}let dt=sub.min(p.lifetime-p.age);let old=Vec3::from_array(p.position);let mut vel=Vec3::from_array(p.velocity);
            let a=forces.iter().fold(g,|a,f|a+f.evaluate_accel(old));vel=(vel+a*dt)*(-stage.drag*dt).exp();
            let mut end=old+vel*dt;
            let surface=stage.ground_z+s.radius;
            if end.z<surface {
                let t=if vel.z<0.{((surface-old.z)/vel.z).clamp(0.,dt)}else{0.};
                let mut hit=old+vel*t;hit.z=surface;
                if vel.z<0.{vel.z=-vel.z*s.restitution;vel.x*=1.-s.friction;vel.y*=1.-s.friction;}end=hit+vel*(dt-t);end.z=end.z.max(surface);hits+=1;
            }
            if let Some((m,b,closed))=&col{if let Some((q,n))=super::xpbd::surface_contact(b,m,old,end,s.radius,*closed){
                end=q;let v=vel.dot(n);if v<0.{vel=(vel-n*v)*(1.-s.friction)-n*(v*s.restitution);}hits+=1;
            }}
            if !finite(end.to_array())||!finite(vel.to_array()){return Err(bad("nonfinite particle integration"))}
            p.position=end.to_array();p.velocity=vel.to_array();p.age=(p.age+dt).min(p.lifetime);
        }}
        stage.particles.retain(|p|p.age<p.lifetime);*self=stage;Ok(hits)
    }
}
