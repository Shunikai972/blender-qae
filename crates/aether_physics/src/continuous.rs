//! Deterministic native rigid sphere CCD using chronological impact events.
//! This is an explicit translational sphere/plane model, not Bullet's arbitrary shape solver.
use super::{ForceField,RigidBodyWorld,ContactManifold,RigidStepReport};
use aether_core::AetherError;
use aether_math::Vec3;
fn bad(s:&str)->AetherError{AetherError::InvalidInput(format!("rigid CCD: {s}"))}
const EPS:f64=1e-10;
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
enum Pair{Ground(usize),Bodies(usize,usize)}
fn normal(a:Vec3,b:Vec3,v:Vec3)->Vec3{(b-a).try_normalize().or_else(||(-v).try_normalize()).unwrap_or(Vec3::X)}
fn valid_vec(v:[f64;3])->bool{v.iter().all(|x|x.is_finite())}
impl RigidBodyWorld{
    /// Chronological swept sphere/plane and sphere/sphere events with residual frame time.
    /// mass=0 is a static body (velocity must be zero). A finite event budget is fail-closed.
    pub fn step_continuous(&mut self,dt:f64,forces:&[ForceField],max_events:usize)->Result<RigidStepReport,AetherError>{
        if !dt.is_finite()||dt<=0.||!(1..=4096).contains(&max_events)||self.bodies.len()>256||!self.ground_z.is_finite()||!valid_vec(self.gravity){return Err(bad("settings"))}
        if self.bodies.iter().any(|b|!valid_vec(b.position)||!valid_vec(b.velocity)||!b.radius.is_finite()||b.radius<=0.||!b.mass.is_finite()||b.mass<0.||b.mass==0.&&b.velocity!=[0.;3]||
            !(0.0..=1.).contains(&b.restitution)||!b.friction.is_finite()||b.friction<0.){return Err(bad("invalid body"))}
        let mut w=self.clone();let n=w.bodies.len();let inv:Vec<_>=w.bodies.iter().map(|b|if b.mass>0.{1./b.mass}else{0.}).collect();
        let mut p:Vec<_>=w.bodies.iter().map(|b|Vec3::from_array(b.position)).collect();let mut v:Vec<_>=w.bodies.iter().map(|b|Vec3::from_array(b.velocity)).collect();
        let g=Vec3::from_array(w.gravity);for i in 0..n{if inv[i]>0.{let a=forces.iter().fold(g,|a,f|a+f.evaluate_accel(p[i]));v[i]=v[i]+a*dt;}}
        if v.iter().any(|x|!valid_vec(x.to_array())){return Err(bad("invalid applied acceleration"))}
        let mut contacts=Vec::new();let mut remaining=dt;let mut ccd=0;let mut events=0;
        while remaining>dt*1e-12{
            let mut first=remaining+1.;let mut pairs=Vec::new();
            let mut candidate=|q:Pair,t:f64|{if t< -EPS||t>remaining{return}let t=t.max(0.);if t+EPS<first{first=t;pairs.clear()}if (t-first).abs()<=EPS{pairs.push(q);}};
            for i in 0..n{if inv[i]==0.{continue}
                let z=p[i].z-w.ground_z-w.bodies[i].radius;
                if z< -EPS||z<=EPS&&v[i].z< -EPS{candidate(Pair::Ground(i),0.)}
                else if v[i].z< -EPS{candidate(Pair::Ground(i),-z/v[i].z)}
            }
            // Swept AABB rejects separated trajectories before solving the quadratic.
            for i in 0..n{for j in i+1..n{if inv[i]+inv[j]==0.{continue}
                let d=p[j]-p[i];let dv=v[j]-v[i];let r=w.bodies[i].radius+w.bodies[j].radius;
                if (d.length_sq()-r*r)< -EPS{candidate(Pair::Bodies(i,j),0.);continue}
                let df=d+dv*remaining;let a=d.to_array();let b=df.to_array();if (0..3).any(|k|a[k].min(b[k])>r||a[k].max(b[k])< -r){continue}
                let vv=dv.length_sq();let q=d.dot(dv);if vv<=EPS*EPS||q>=0.{continue}
                let c=d.length_sq()-r*r;
                if c<=EPS{candidate(Pair::Bodies(i,j),0.);continue}
                let discr=q*q-vv*c;if discr<0.{continue}let t=c/(-q+discr.sqrt());candidate(Pair::Bodies(i,j),t);
            }}
            if pairs.is_empty(){for i in 0..n{p[i]=p[i]+v[i]*remaining;}break}
            if events>=max_events{return Err(bad("contact event budget exhausted"))}events+=1;
            for i in 0..n{p[i]=p[i]+v[i]*first;}remaining-=first;
            if first>EPS{ccd+=pairs.len()}
            for pair in pairs{match pair{
                Pair::Ground(i)=>{
                    let b=&w.bodies[i];let z=w.ground_z+b.radius;let pen=(z-p[i].z).max(0.);p[i].z=z;
                    let jn=(-(1.+b.restitution)*v[i].z/inv[i]).max(0.);v[i].z+=jn*inv[i];
                    let vt=Vec3::new(v[i].x,v[i].y,0.);let speed=vt.length();if speed>EPS{v[i]=v[i]-vt*(b.friction*jn*inv[i]/speed).min(1.);}
                    contacts.push(ContactManifold{body_a:b.name.clone(),body_b:"Ground".into(),point:[p[i].x,p[i].y,w.ground_z],normal:[0.,0.,1.],penetration:pen,normal_impulse:jn});
                }
                Pair::Bodies(i,j)=>{
                    let a=&w.bodies[i];let b=&w.bodies[j];let d=p[j]-p[i];let n=normal(p[i],p[j],v[j]-v[i]);let invsum=inv[i]+inv[j];
                    let pen=(a.radius+b.radius-d.length()).max(0.);
                    if pen>0.{let corr=n*(pen/invsum);p[i]=p[i]-corr*inv[i];p[j]=p[j]+corr*inv[j];}
                    let rv=v[j]-v[i];let approach=rv.dot(n);
                    let jn=(-(1.+a.restitution.min(b.restitution))*approach/invsum).max(0.);
                    let vt=rv-n*approach;let tan=vt.length();let tangent_impulse=if tan>EPS{-vt*((a.friction*b.friction).sqrt()*jn/tan).min(1./invsum)}else{Vec3::ZERO};
                    let impulse=n*jn+tangent_impulse;v[i]=v[i]-impulse*inv[i];v[j]=v[j]+impulse*inv[j];
                    contacts.push(ContactManifold{body_a:a.name.clone(),body_b:b.name.clone(),point:(p[i]+n*a.radius).to_array(),normal:n.to_array(),penetration:pen,normal_impulse:jn});
                }
            }}
        }
        let mut ke=0.;let mut pe=0.;
        for i in 0..n{if !valid_vec(p[i].to_array())||!valid_vec(v[i].to_array())||inv[i]>0.&&p[i].z<w.ground_z+w.bodies[i].radius-1e-8{return Err(bad("unresolved or non-finite contact"))}
            let b=&mut w.bodies[i];b.position=p[i].to_array();b.velocity=v[i].to_array();
            ke+=0.5*b.mass*v[i].length_sq();pe-=b.mass*g.dot(p[i]-Vec3::new(0.,0.,w.ground_z+b.radius));
        }
        w.frame=w.frame.checked_add(1).ok_or_else(||bad("frame overflow"))?;
        if !ke.is_finite()||!pe.is_finite(){return Err(bad("non-finite energy"))}*self=w;
        Ok(RigidStepReport{contacts,total_kinetic_j:ke,total_potential_j:pe,total_energy_j:ke+pe,ccd_clamps:ccd})
    }
}
