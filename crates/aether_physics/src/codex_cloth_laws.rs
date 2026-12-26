//! Linear spring channels and angular face-centroid hinges from Blender 5.2.2:
//! cloth.cc (spring topology), SIM_mass_spring.cc and implicit_blender.cc.
//! Angle forces are explicit contributions to the implicit linear solve, as upstream.
use super::{Step,Spring};
use crate::ClothSimulation;
use aether_geometry::Mesh;
use aether_math::Vec3;
use std::collections::BTreeMap;

#[derive(Clone,Copy,Debug)]
pub struct BlenderMaterial {
    pub tension:f64, pub compression:f64, pub shear:f64, pub bend:f64,
    pub tension_damping:f64, pub compression_damping:f64, pub shear_damping:f64, pub bend_damping:f64,
}
#[derive(Clone,Copy,Debug)]
pub(super) enum Compression { Slack, ChoiKo{stiffness:f64,damping:f64} }
impl Compression {
    /// Returns signed axial force, axial stiffness (negative diagonal Jacobian), damping.
    pub(super) fn law(self,len:f64,rest:f64)->Option<(f64,f64,f64)> {
        let Self::ChoiKo{stiffness:k,damping} = self else { return None };
        let x=len/rest;
        // The reference defines this Jacobian directly; it omits 1/rest.
        let f=k*((((-11.541*x+34.193)*x-39.083)*x+23.116)*x-9.713);
        let linear=k*(len-rest);
        let deriv=k*((-46.164*x+102.579)*x*x-78.166*x+23.116);
        Some(if f<linear {(linear,k,damping)}else{(f,deriv,damping)})
    }
}
#[derive(Clone,Debug)]
struct Hinge{a:usize,b:usize,pa:Vec<usize>,pb:Vec<usize>,rest:f64,k:f64}
fn avg(v:&[Vec3],indices:&[usize])->Vec3{
    indices.iter().fold(Vec3::ZERO,|s,&i|s+v[i])/(indices.len() as f64)
}
fn normal(v:Vec3)->Vec3{
    let l=v.length(); if l>1e-14{v/l}else{Vec3::ZERO}
}
impl Hinge {
    fn pose(&self,x:&[Vec3])->(Vec3,Vec3,f64){
        let e=x[self.a]-x[self.b];
        let na=normal(e.cross(avg(x,&self.pa)-x[self.b]));
        let nb=normal((x[self.b]-x[self.a]).cross(avg(x,&self.pb)-x[self.a]));
        (na,nb,normal(e).dot(na.cross(nb)).atan2(na.dot(nb)))
    }
    fn add_force(&self,x:&[Vec3],v:&[Vec3],damping:f64,f:&mut[Vec3]){
        let (na,nb,theta)=self.pose(x);
        let ve=(v[self.a]+v[self.b])*0.5;
        let strength=self.k*(theta-self.rest)-damping*((avg(v,&self.pa)-ve).dot(na)+(avg(v,&self.pb)-ve).dot(nb));
        for &idx in &self.pa {f[idx]=f[idx]+na*(strength/(self.pa.len() as f64));}
        for &idx in &self.pb {f[idx]=f[idx]+nb*(strength/(self.pb.len() as f64));}
        let fe=(na+nb)*(0.5*strength);
        for id in [self.a,self.b] {f[id]=f[id]-fe;}
    }
}

#[derive(Clone,Debug)]
pub struct BlenderSprings{
    vertex_count:usize, links:Vec<Spring>, laws:Vec<Compression>, hinges:Vec<Hinge>, bend_damping:f64,
}
impl BlenderSprings{
    /// Uniform per-material coefficients on the supplied rest topology. No
    /// vgroup stiffness, sewing, shrink maps, collision objects or internal springs.
    pub fn from_mesh(mesh:&Mesh, m:BlenderMaterial)->Result<Self,&'static str>{
        if [m.tension,m.compression,m.shear,m.bend,m.tension_damping,m.compression_damping,m.shear_damping,m.bend_damping].iter().any(|a| !a.is_finite() || *a<0.) {return Err("invalid spring material")}
        let x:Vec<_>=mesh.vertices.iter().copied().map(Vec3::from_array).collect();
        if mesh.vertices.iter().flatten().any(|v|!v.is_finite()){return Err("nonfinite rest position")}
        let n=x.len();
        if mesh.edges.iter().any(|p|p[0]==p[1] || p.iter().any(|&i|i as usize>=n)) || mesh.faces.iter().any(|p|p.vertices.len()<3 || p.vertices.iter().any(|&i|i as usize>=n)){return Err("invalid rest topology")}
        let mut incident=BTreeMap::<(usize,usize),Vec<usize>>::new();
        let ordered=|a:usize,b:usize|(a.min(b),a.max(b));
        for (i,p) in mesh.faces.iter().enumerate(){for (j,&a) in p.vertices.iter().enumerate(){
            let b=p.vertices[(j+1)%p.vertices.len()];incident.entry(ordered(a as usize,b as usize)).or_default().push(i);
        }}
        let mut out=Self{vertex_count:n,links:Vec::new(),laws:Vec::new(),hinges:Vec::new(),bend_damping:m.bend_damping};
        if mesh.edges.is_empty(){return Ok(out)}
        let avg_len=mesh.edges.iter().map(|p|x[p[0] as usize].distance(x[p[1] as usize])).sum::<f64>()/(mesh.edges.len() as f64);
        let scale=1./(avg_len+f64::from(f32::EPSILON));
        let mut add_hinge=|a,b,pa,pb,k|{let mut h=Hinge{a,b,pa,pb,rest:0.,k};h.rest=h.pose(&x).2;out.hinges.push(h);};
        for p in &mesh.edges {
            let (a,b)=ordered(p[0] as usize,p[1] as usize);let rest=x[a].distance(x[b]);
            if rest<=1e-14 {return Err("zero length edge")}
            out.links.push(Spring{a,b,rest,k:m.tension*scale,damping:m.tension_damping});
            out.laws.push(Compression::ChoiKo{stiffness:m.compression*scale,damping:m.compression_damping});
            if let Some(fs)=incident.get(&(a,b)) {if fs.len()==2 {
                let poly=|idx:usize| mesh.faces[idx].vertices.iter().map(|&v|v as usize).collect();
                add_hinge(a,b,poly(fs[0]),poly(fs[1]),m.bend*rest*0.1);
            }}
        }
        for f in &mesh.faces{
            let v:Vec<usize>=f.vertices.iter().map(|&i|i as usize).collect();let n=v.len();
            for a0 in 0..n{for b0 in a0+2..n{
                if a0==0 && b0+1==n {continue}
                let (a,b)=ordered(v[a0],v[b0]);let rest=x[a].distance(x[b]);
                if rest<=1e-14{return Err("zero length diagonal")}
                out.links.push(Spring{a,b,rest,k:m.shear*scale,damping:m.shear_damping});
                out.laws.push(Compression::Slack);
                let pa=v[a0..=b0].to_vec();let pb=v[..=a0].iter().chain(&v[b0..]).copied().collect();
                add_hinge(a,b,pa,pb,m.bend*rest*0.1);
            }}
        }
        Ok(out)
    }
    pub fn step(&self,step:Step,sim:&mut ClothSimulation,vel:&mut [Vec3],forces:&[[f64;3]])->Result<usize,&'static str>{
        self.step_with_solver(step,sim,vel,forces,true)
    }
    /// For numerical comparisons: false retains the tighter general CG solve;
    /// true uses Blender's reference iteration rule. Test tolerances are independent.
    pub fn step_with_solver(&self,step:Step,sim:&mut ClothSimulation,vel:&mut [Vec3],forces:&[[f64;3]],reference_cg:bool)->Result<usize,&'static str>{
        if sim.mesh.vertices.len()!=self.vertex_count || self.vertex_count!=forces.len() || vel.len()!=self.vertex_count{return Err("cloth state size mismatch")}
        let x:Vec<_>=sim.mesh.vertices.iter().copied().map(Vec3::from_array).collect();
        let mut f:Vec<_>=forces.iter().copied().map(Vec3::from_array).collect();
        for h in &self.hinges{h.add_force(&x,vel,self.bend_damping,&mut f)}
        let f:Vec<_>=f.into_iter().map(Vec3::to_array).collect();
        step.solve_channels(sim,vel,&self.links,&f,Some(&self.laws),reference_cg)
    }
}

/// BMesh's projected ear order for triangular or strictly convex quad panels.
/// It is not the fixed quad split used to distribute pressure, and does not
/// attempt to handle concave/degenerate faces or general n-gons.
pub fn signed_panel_volume(vertices:&[[f64;3]],faces:&[aether_geometry::Face])->Result<f64,&'static str>{
    let mut total=0.;
    let det=|a:Vec3,b:Vec3,c:Vec3|a.dot(b.cross(c));
    for f in faces {
        if f.vertices.iter().any(|&i|(i as usize)>=vertices.len()) {return Err("invalid panel index")}
        let at=|i:usize|Vec3::from_array(vertices[f.vertices[i] as usize]);
        match f.vertices.len(){
            3=>{total+=det(at(0),at(1),at(2));}
            4=>{
                let v=[at(0),at(1),at(2),at(3)];
                let n=(v[2]-v[0]).cross(v[3]-v[1]);
                if (0..4).any(|i| n.dot((v[i]-v[(i+3)%4]).cross(v[(i+1)%4]-v[i]))<=0.){
                    return Err("unsupported nonconvex or degenerate quad projection");
                }
                // First ear at vertex zero: (3,0,1); remaining (1,2,3).
                total+=det(v[3],v[0],v[1])+det(v[1],v[2],v[3]);
            }
            _=>return Err("only triangle and convex quad panels are supported"),
        }
    }
    if !total.is_finite(){return Err("nonfinite panel volume")}
    Ok(total/6.)
}

#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn compression_laws(){
        assert_eq!(Compression::Slack.law(1.,2.),None);
        let law=Compression::ChoiKo{stiffness:10.,damping:2.};
        let (f,k,d)=law.law(1.,2.).unwrap(); assert_eq!((f,k,d),(-10.,10.,2.));
    }
    #[test]fn cube_has_distinct_channels_and_conservative_hinges(){
        let cube=Mesh::create_box("c",[2.;3]);
        let m=BlenderMaterial{tension:15.,compression:15.,shear:15.,bend:0.5,tension_damping:5.,compression_damping:5.,shear_damping:5.,bend_damping:0.5};
        let model=BlenderSprings::from_mesh(&cube,m).unwrap();assert_eq!((model.links.len(),model.hinges.len()),(24,24));
        let mut x:Vec<_>=cube.vertices.iter().copied().map(Vec3::from_array).collect();
        let mut forces=vec![Vec3::ZERO;8];let v=vec![Vec3::ZERO;8];
        for h in &model.hinges{h.add_force(&x,&v,m.bend_damping,&mut forces)}
        assert!(forces.iter().all(|f|f.length()<1e-12));x[1]=x[1]+Vec3::new(0.1,0.2,-0.25);
        for h in &model.hinges{h.add_force(&x,&v,m.bend_damping,&mut forces)}
        assert!(forces.iter().any(|f|f.length()>1e-6));assert!(forces.into_iter().fold(Vec3::ZERO,|a,b|a+b).length()<1e-12);
    }
}
