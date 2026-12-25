//! Native 3D rigid sphere/OBB dynamics with angular inertia, SAT contacts,
//! Coulomb friction and ball joints. Sequential impulses, discrete substeps and
//! approximate OBB/OBB support contacts are deliberately not called Bullet parity.
use aether_core::AetherError;
use aether_math::Vec3;
use serde::{Deserialize,Serialize};
use super::ForceField;
fn bad(s:&str)->AetherError{AetherError::InvalidInput(format!("rigid 3D: {s}"))}
type Q=[f64;4]; // x,y,z,w
fn qmul(a:Q,b:Q)->Q{
    let u=Vec3::new(a[0],a[1],a[2]);let v=Vec3::new(b[0],b[1],b[2]);let p=v*a[3]+u*b[3]+u.cross(v);
    [p.x,p.y,p.z,a[3]*b[3]-u.dot(v)]
}
fn qnorm(q:Q)->Option<Q>{let n=q.iter().map(|x|x*x).sum::<f64>().sqrt();(n.is_finite()&&n>1e-12).then(||q.map(|x|x/n))}
fn rotate(q:Q,v:Vec3)->Vec3{let u=Vec3::new(q[0],q[1],q[2]);v+u.cross(v)*(2.*q[3])+u.cross(u.cross(v))*2.}
fn inv_rotate(q:Q,v:Vec3)->Vec3{rotate([-q[0],-q[1],-q[2],q[3]],v)}
fn integrate_q(q:Q,w:Vec3,dt:f64)->Option<Q>{let n=w.length();if !n.is_finite(){return None}if n*dt<1e-12{return Some(q)}let t=0.5*n*dt;let v=w/n*t.sin();qnorm(qmul([v.x,v.y,v.z,t.cos()],q))}
fn arr(v:Vec3)->[f64;3]{v.to_array()}
fn v(a:[f64;3])->Vec3{Vec3::from_array(a)}
fn finite(a:[f64;3])->bool{a.iter().all(|x|x.is_finite())}
#[derive(Clone,Copy,Debug,Serialize,Deserialize)]
pub enum RigidShape3D{Sphere{radius:f64},Box{half:[f64;3]}}
impl RigidShape3D{
    fn dimensions(self)->[f64;3]{match self{Self::Sphere{radius}=>[radius;3],Self::Box{half}=>half}}
    fn bound(self)->f64{match self{Self::Sphere{radius}=>radius,Self::Box{half}=>v(half).length()}}
    fn inv_inertia(self,m:f64)->Vec3{if m==0.{return Vec3::ZERO}match self{
        Self::Sphere{radius}=>Vec3::new(1.,1.,1.)*(2.5/(m*radius*radius)),
        Self::Box{half:[x,y,z]}=>Vec3::new(3./(m*(y*y+z*z)),3./(m*(x*x+z*z)),3./(m*(x*x+y*y))),
    }}
}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct RigidBody3D{pub shape:RigidShape3D,pub mass:f64,pub position:[f64;3],pub orientation:Q,pub velocity:[f64;3],pub angular_velocity:[f64;3],pub restitution:f64,pub friction:f64,pub linear_damping:f64,pub angular_damping:f64}
impl RigidBody3D{
    fn inv_mass(&self)->f64{if self.mass>0.{1./self.mass}else{0.}}
    fn axes(&self)->[Vec3;3]{[Vec3::X,Vec3::Y,Vec3::Z].map(|a|rotate(self.orientation,a))}
    fn inertia(&self,w:Vec3)->Vec3{let l=inv_rotate(self.orientation,w);let i=self.shape.inv_inertia(self.mass);rotate(self.orientation,Vec3::new(l.x*i.x,l.y*i.y,l.z*i.z))}
    fn local_world(&self,p:[f64;3])->Vec3{v(self.position)+rotate(self.orientation,v(p))}
    fn support(&self,n:Vec3)->Vec3{let p=v(self.position);match self.shape{
        RigidShape3D::Sphere{radius}=>p+n*radius,
        RigidShape3D::Box{half}=>self.axes().into_iter().zip(half).fold(p,|p,(a,r)|{let d=a.dot(n);p+a*(if d.abs()<1e-9{0.}else{r*d.signum()})}),
    }}
    /// Current world-space oriented box corners or the sphere's six extrema.
    pub fn extreme_points(&self)->Vec<[f64;3]>{match self.shape{
        RigidShape3D::Sphere{radius}=>[Vec3::X,Vec3::Y,Vec3::Z,-Vec3::X,-Vec3::Y,-Vec3::Z].into_iter().map(|a|arr(v(self.position)+a*radius)).collect(),
        RigidShape3D::Box{half}=> (0..8).map(|k|arr(self.local_world(std::array::from_fn(|a|if k&(1<<a)!=0{half[a]}else{-half[a]})))).collect(),
    }}
}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct BallJoint3D{pub a:usize,pub b:usize,pub anchor_a:[f64;3],pub anchor_b:[f64;3],pub compliance:f64,#[serde(default)]pub disable_collisions_between_linked_bodies:bool}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct RigidWorld3D{pub bodies:Vec<RigidBody3D>,pub joints:Vec<BallJoint3D>,pub gravity:[f64;3],pub ground_z:Option<f64>,pub frame:u64}
#[derive(Clone,Copy,Debug)]
pub struct RigidSettings3D{pub dt:f64,pub minimum_substeps:usize,pub max_substeps:usize,pub iterations:usize}
impl Default for RigidSettings3D{fn default()->Self{Self{dt:1./24.,minimum_substeps:4,max_substeps:128,iterations:16}}}
#[derive(Clone,Debug)]
pub struct RigidReport3D{pub substeps:usize,pub contacts:usize,pub max_penetration_m:f64,pub max_joint_error_m:f64,pub kinetic_j:f64}
#[derive(Clone,Debug)]
struct Contact{a:Option<usize>,b:usize,p:Vec3,n:Vec3,pen:f64,normal_impulse:f64,tangent_impulse:Vec3,rebound:f64}
fn sphere_box(s:&RigidBody3D,r:f64,b:&RigidBody3D,half:[f64;3])->Option<(Vec3,Vec3,f64)>{
    let center=v(s.position);let q=inv_rotate(b.orientation,center-v(b.position));let qa=arr(q);let p=std::array::from_fn(|i|qa[i].clamp(-half[i],half[i]));
    let world=b.local_world(p);let d=world-center;let len=d.length();if len>=r{return None}
    if len>1e-12{let n=d/len;return Some((world,n,r-len))}
    let a=(0..3).min_by(|&i,&j|(half[i]-qa[i].abs()).total_cmp(&(half[j]-qa[j].abs())))?;
    let out=b.axes()[a]*if qa[a]>=0.{1.}else{-1.};let dist=half[a]-qa[a].abs();
    Some((center+out*dist,-out,r+dist))
}
fn overlap(a:&RigidBody3D,b:&RigidBody3D)->Option<(Vec3,Vec3,f64)>{
    let ca=v(a.position);let cb=v(b.position);let d=cb-ca;
    if d.length_sq()>(a.shape.bound()+b.shape.bound()).powi(2){return None}
    match (a.shape,b.shape){
        (RigidShape3D::Sphere{radius:r},RigidShape3D::Sphere{radius:s})=>{let len=d.length();let pen=r+s-len;if pen<=0.{return None}let n=d.try_normalize().unwrap_or(Vec3::X);Some((ca+n*(r-pen*0.5),n,pen))},
        (RigidShape3D::Sphere{radius:r},RigidShape3D::Box{half})=>sphere_box(a,r,b,half),
        (RigidShape3D::Box{half},RigidShape3D::Sphere{radius:r})=>sphere_box(b,r,a,half).map(|(p,n,z)|(p,-n,z)),
        (RigidShape3D::Box{half:ha},RigidShape3D::Box{half:hb})=>{
            let aa=a.axes();let ab=b.axes();let mut axes=aa.into_iter().chain(ab).collect::<Vec<_>>();for x in aa{for y in ab{if let Some(z)=x.cross(y).try_normalize(){axes.push(z)}}}
            let mut min=f64::INFINITY;let mut best=Vec3::X;
            for x in axes{
                let ra=aa.into_iter().zip(ha).map(|(a,h)|h*a.dot(x).abs()).sum::<f64>();
                let rb=ab.into_iter().zip(hb).map(|(a,h)|h*a.dot(x).abs()).sum::<f64>();let proj=d.dot(x);
                let pen=ra+rb-proj.abs();if pen<=0.{return None}if pen<min{min=pen;best=if proj>=0.{x}else{-x};}
            }
            // Support midpoint is a bounded approximation (not clipped polygon manifold).
            Some(((a.support(best)+b.support(-best))*0.5,best,min))
        }
    }
}
fn point_vel(body:&RigidBody3D,p:Vec3)->Vec3{v(body.velocity)+v(body.angular_velocity).cross(p-v(body.position))}
fn effective(body:&RigidBody3D,p:Vec3,n:Vec3)->f64{let r=p-v(body.position);body.inv_mass()+n.dot(body.inertia(r.cross(n)).cross(r))}
fn impulse(body:&mut RigidBody3D,p:Vec3,j:Vec3){
    if body.mass==0.{return}let r=p-v(body.position);
    body.velocity=arr(v(body.velocity)+j*body.inv_mass());body.angular_velocity=arr(v(body.angular_velocity)+body.inertia(r.cross(j)));
}
fn relative(w:&RigidWorld3D,a:Option<usize>,b:usize,p:Vec3)->Vec3{point_vel(&w.bodies[b],p)-a.map_or(Vec3::ZERO,|i|point_vel(&w.bodies[i],p))}
fn apply(w:&mut RigidWorld3D,a:Option<usize>,b:usize,p:Vec3,j:Vec3){if let Some(i)=a{impulse(&mut w.bodies[i],p,-j)}impulse(&mut w.bodies[b],p,j)}
fn denom(w:&RigidWorld3D,a:Option<usize>,b:usize,p:Vec3,n:Vec3)->f64{effective(&w.bodies[b],p,n)+a.map_or(0.,|i|effective(&w.bodies[i],p,n))}
impl RigidWorld3D{
    fn detect(&self)->Vec<Contact>{
        let mut contacts=Vec::new();
        let mut add=|a:Option<usize>,b:usize,p:Vec3,n:Vec3,pen:f64|{
            let e=self.bodies[b].restitution*a.map_or(1.,|i|self.bodies[i].restitution);
            let approach=relative(self,a,b,p).dot(n);let rebound=if approach< -0.5{-e*approach}else{0.};
            contacts.push(Contact{a,b,p,n,pen,normal_impulse:0.,tangent_impulse:Vec3::ZERO,rebound});
        };
        if let Some(z)=self.ground_z{for (i,b) in self.bodies.iter().enumerate(){if b.mass==0.{continue}
            // Keep individual corners against the floor; allows contact torque and tipping.
            for p in b.extreme_points(){if p[2]<z{add(None,i,Vec3::new(p[0],p[1],z),Vec3::Z,z-p[2]);}}
        }}
        let excluded:std::collections::BTreeSet<_>=self.joints.iter().filter(|j|j.disable_collisions_between_linked_bodies).map(|j|(j.a.min(j.b),j.a.max(j.b))).collect();
        for i in 0..self.bodies.len(){for j in i+1..self.bodies.len(){if self.bodies[i].mass+self.bodies[j].mass==0.||excluded.contains(&(i,j)){continue}if let Some((p,n,pen))=overlap(&self.bodies[i],&self.bodies[j]){add(Some(i),j,p,n,pen);}}}contacts
    }
    /// Transactional frame with bounded adaptive substeps. Collision detection is discrete
    /// inside substeps; a too-large required budget errors rather than silently tunneling.
    pub fn step(&mut self,s:RigidSettings3D,force:&[ForceField])->Result<RigidReport3D,AetherError>{
        if self.bodies.len()>256||self.joints.len()>512||!finite(self.gravity)||self.ground_z.is_some_and(|x|!x.is_finite())||!s.dt.is_finite()||s.dt<=0.||s.minimum_substeps==0||s.max_substeps>512||s.minimum_substeps>s.max_substeps||!(1..=128).contains(&s.iterations){return Err(bad("settings"))}
        let mut w=self.clone();let g=v(w.gravity);
        let mut safe=s.minimum_substeps;
        for b in &mut w.bodies{
            if !b.mass.is_finite()||b.mass<0.||b.shape.dimensions().iter().any(|x|!x.is_finite()||*x<=0.)||!finite(b.position)||!finite(b.velocity)||!finite(b.angular_velocity)||!(0.0..=1.).contains(&b.restitution)||[b.friction,b.linear_damping,b.angular_damping].iter().any(|x|!x.is_finite()||*x<0.)||
                b.mass==0.&&(b.velocity!=[0.;3]||b.angular_velocity!=[0.;3]){return Err(bad("body state"))}
            b.orientation=qnorm(b.orientation).ok_or_else(||bad("quaternion"))?;
            if b.mass>0.{let a=force.iter().fold(g,|a,f|a+f.evaluate_accel(v(b.position)));
                let speed=v(b.velocity).length()+v(b.angular_velocity).length()*b.shape.bound()+a.length()*s.dt;
                let extent=b.shape.dimensions().into_iter().fold(f64::INFINITY,f64::min);
                safe=safe.max((speed*s.dt/(0.2*extent)).ceil() as usize);}
        }
        if safe>s.max_substeps{return Err(bad("substep motion budget"))}
        if w.joints.iter().any(|j|j.a>=w.bodies.len()||j.b>=w.bodies.len()||j.a==j.b||!finite(j.anchor_a)||!finite(j.anchor_b)||!j.compliance.is_finite()||j.compliance<0.){return Err(bad("joint"))}
        let dt=s.dt/safe as f64;
        let mut report=RigidReport3D{substeps:safe,contacts:0,max_penetration_m:0.,max_joint_error_m:0.,kinetic_j:0.};
        for _ in 0..safe{
            for b in &mut w.bodies{if b.mass==0.{continue}
                let a=force.iter().fold(g,|a,f|a+f.evaluate_accel(v(b.position)));b.velocity=arr((v(b.velocity)+a*dt)*(-b.linear_damping*dt).exp());b.angular_velocity=arr(v(b.angular_velocity)*(-b.angular_damping*dt).exp());
                b.position=arr(v(b.position)+v(b.velocity)*dt);b.orientation=integrate_q(b.orientation,v(b.angular_velocity),dt).ok_or_else(||bad("angular instability"))?;
            }
            let mut contacts=w.detect();report.contacts+=contacts.len();for c in &contacts{report.max_penetration_m=report.max_penetration_m.max(c.pen);}
            let joints=w.joints.clone();
            for _ in 0..s.iterations{
                for c in &mut contacts{
                    let n=c.n;let rv=relative(&w,c.a,c.b,c.p);let vn=rv.dot(n);
                    let d=denom(&w,c.a,c.b,c.p,n);if d<=1e-12{continue}
                    let bias=(0.15*(c.pen-0.0005).max(0.)/dt).min(1.0);let want=c.rebound.max(bias);
                    let added=(c.normal_impulse+(want-vn)/d).max(0.);let change=added-c.normal_impulse;c.normal_impulse=added;apply(&mut w,c.a,c.b,c.p,n*change);
                    let rv=relative(&w,c.a,c.b,c.p);let tangent=rv-n*rv.dot(n);let speed=tangent.length();
                    if speed>1e-10{
                        let dir=tangent/speed;let d=denom(&w,c.a,c.b,c.p,dir);if d<=1e-12{continue}
                        let mu=(w.bodies[c.b].friction*c.a.map_or(1.,|i|w.bodies[i].friction)).sqrt();
                        let mut j=c.tangent_impulse-dir*(speed/d);let max=mu*c.normal_impulse;let len=j.length();if len>max{j=j*(max/len)}
                        apply(&mut w,c.a,c.b,c.p,j-c.tangent_impulse);c.tangent_impulse=j;
                    }
                }
                for j in &joints{
                    let a=w.bodies[j.a].local_world(j.anchor_a);let b=w.bodies[j.b].local_world(j.anchor_b);let e=b-a;
                    for n in [Vec3::X,Vec3::Y,Vec3::Z]{
                        let dv=point_vel(&w.bodies[j.b],b)-point_vel(&w.bodies[j.a],a);let d=effective(&w.bodies[j.a],a,n)+effective(&w.bodies[j.b],b,n)+j.compliance/(dt*dt);
                        if d<=1e-12{continue}let impulse_value=n*((-dv.dot(n)-0.25*e.dot(n)/dt)/d);
                        impulse(&mut w.bodies[j.a],a,-impulse_value);impulse(&mut w.bodies[j.b],b,impulse_value);
                    }
                }
            }
            // Conservative positional separation; not an exact clipped contact manifold.
            for c in &contacts{
                let a=c.a.map_or(0.,|i|w.bodies[i].inv_mass());let b=w.bodies[c.b].inv_mass();let total=a+b;if total<=0.{continue}
                let correction=c.n*(0.2*(c.pen-0.0005).max(0.)/total);
                if let Some(i)=c.a{w.bodies[i].position=arr(v(w.bodies[i].position)-correction*a);}
                w.bodies[c.b].position=arr(v(w.bodies[c.b].position)+correction*b);
            }
            if w.bodies.iter().any(|b|!finite(b.position)||!finite(b.velocity)||!finite(b.angular_velocity)||qnorm(b.orientation).is_none()){return Err(bad("nonfinite solver state"))}
        }
        for j in &w.joints{report.max_joint_error_m=report.max_joint_error_m.max((w.bodies[j.a].local_world(j.anchor_a)-w.bodies[j.b].local_world(j.anchor_b)).length());}
        for b in &w.bodies{
            if b.mass==0.{continue}let wi=inv_rotate(b.orientation,v(b.angular_velocity));let ii=b.shape.inv_inertia(b.mass);
            report.kinetic_j+=0.5*b.mass*v(b.velocity).length_sq()+0.5*(wi.x*wi.x/ii.x+wi.y*wi.y/ii.y+wi.z*wi.z/ii.z);
        }
        if !report.kinetic_j.is_finite(){return Err(bad("energy"))}
        w.frame=w.frame.checked_add(1).ok_or_else(||bad("frame overflow"))?;*self=w;Ok(report)
    }
}
