//! Linearized backward Euler, projected matrix-free CG (Baraff-Witkin).
#[path="codex_cloth_laws.rs"]
pub mod blender_laws;
use super::{ClothSimulation,resolve_cloth_self_collision};
use aether_math::Vec3;
use aether_geometry::{Mesh,build_edge_to_faces};

#[derive(Debug,Clone,Copy)]
pub struct Spring {
    pub a:usize,
    pub b:usize,
    pub rest:f64,
    pub k:f64,
    pub damping:f64,
}

/// Structural edges, polygon diagonals and opposite-vertex bend springs.
/// Bend springs approximate angular flexion, without a dihedral Hessian.
pub fn springs(m:&Mesh, stretch:f64, shear:f64, bend:f64, damping:f64)->Vec<Spring>{
    let mut springs=Vec::new();
    let mut push=|a:u32,b:u32,k:f64|{
        let (a,b)=(a as usize,b as usize);
        if a!=b && k!=0. {
            let rest=Vec3::from_array(m.vertices[a]).distance(Vec3::from_array(m.vertices[b]));
            springs.push(Spring{a,b,rest,k,damping});
        }
    };
    for &[a,b] in &m.edges{ push(a,b,stretch); }
    for f in &m.faces{
        let v=&f.vertices;
        for i in 0..v.len(){
            for j in i+2..v.len(){
                if i!=0 || j+1!=v.len(){ push(v[i],v[j],shear); }
            }
        }
    }
    for ([a,b],faces) in build_edge_to_faces(m){
        if faces.len()!=2 {continue;}
        let opposite=|i:usize|m.faces[faces[i] as usize].vertices.iter().find(|&&v|v!=a && v!=b);
        if let (Some(&x),Some(&y))=(opposite(0),opposite(1)){push(x,y,bend);}
    }
    springs
}

fn dot(x:&[Vec3],y:&[Vec3])->f64{x.iter().zip(y).map(|(&a,&b)|a.dot(b)).sum()}

#[derive(Debug,Clone,Copy)]
pub struct Step {
    pub dt:f64,
    pub mass:f64,
    pub drag:f64,
    pub thickness:f64,
    pub max_iterations:usize,
}
impl Step {
    /// Returns CG iteration count. On solver failure neither position nor velocity changes.
    pub fn solve(self,sim:&mut ClothSimulation,vel:&mut [Vec3],links:&[Spring],forces:&[[f64;3]])->Result<usize,&'static str>{
        self.solve_channels(sim,vel,links,forces,None,false)
    }
    fn solve_channels(self,sim:&mut ClothSimulation,vel:&mut [Vec3],links:&[Spring],forces:&[[f64;3]],
                      laws:Option<&[blender_laws::Compression]>,reference_cg:bool)->Result<usize,&'static str>{
        if laws.is_some_and(|x|x.len()!=links.len()){return Err("spring law count mismatch")}
        let n=sim.mesh.vertices.len();
        let h=self.dt;
        let m=self.mass;
        if vel.len()!=n || forces.len()!=n || ![h,m,self.drag,self.thickness].iter().all(|v|v.is_finite())
            || h<=0. || m<=0. || self.drag<0. || self.thickness<0.
            || sim.pinned.iter().any(|&i|i>=n) {return Err("invalid implicit step");}
        let mut v=vel.to_vec();
        for &i in &sim.pinned {v[i]=Vec3::ZERO;}
        let mut r:Vec<_>=forces.iter().zip(&v).map(|(&f,&u)|
            (Vec3::from_array(f)+Vec3::from_array(sim.gravity)*m-u*self.drag)*h).collect();
        let mut terms=Vec::with_capacity(links.len());
        for (index,&Spring{a,b,rest,k,damping}) in links.iter().enumerate(){
            if a>=n || b>=n || a==b || ![rest,k,damping].iter().all(|&x|x.is_finite() && x>=0.){
                return Err("invalid spring");
            }
            let d=Vec3::from_array(sim.mesh.vertices[b])-Vec3::from_array(sim.mesh.vertices[a]);
            let len=d.length();
            if len<=1e-12 {continue;}
            let dir=d/len;
            let dv=v[b]-v[a];
            let u=dv.dot(dir);
            // Clamp negative transverse eigenvalues under compression to preserve SPD.
            let (axial_force,axial,transverse,damping)=if let Some(mode)=laws.filter(|_|len<rest) {
                let Some((force,j,d))=mode[index].law(len,rest) else{continue};
                (force,j,0.,d)
            } else {(k*(len-rest),k,k*(1.-rest/len).max(0.),damping)};
            let f=dir*(axial_force+damping*u);
            let jx=dv*transverse+dir*((axial-transverse)*u);
            let rhs=f*h+jx*(h*h);
            r[a]=r[a]+rhs;
            r[b]=r[b]-rhs;
            terms.push((a,b,dir,h*h*transverse,h*h*(axial-transverse)+h*damping));
        }
        // A = M - h Jv - h^2 Jx, projected onto free coordinates.
        for &i in &sim.pinned{r[i]=Vec3::ZERO;}
        let mut p=r.clone();
        let mut x=vec![Vec3::ZERO;n];
        let mut ap=x.clone();
        let mut rr=dot(&r,&r);
        // Exact reference algorithm's *iteration rule*, not the acceptance test:
        // implicit_blender.cc::cg_filtered uses epsilon=0.01 and eps^2 |B|^2.
        // Keep the pre-existing general solver's tighter 1e-9 relative residual.
        let threshold=rr*if reference_cg {0.01_f64.powi(2)} else {1e-18};
        let mut it=0;
        while rr>threshold && it<self.max_iterations{
            for i in 0..n{ap[i]=p[i]*(m+h*self.drag);}
            for &(a,b,d,t,l) in &terms{
                let u=p[a]-p[b];
                let q=u*t+d*(l*d.dot(u));
                ap[a]=ap[a]+q;
                ap[b]=ap[b]-q;
            }
            for &i in &sim.pinned{ap[i]=Vec3::ZERO;}
            let den=dot(&p,&ap);
            if den<=0. || !den.is_finite(){return Err("non-positive CG curvature");}
            let alpha=rr/den;
            for i in 0..n{
                x[i]=x[i]+p[i]*alpha;
                r[i]=r[i]-ap[i]*alpha;
            }
            let next=dot(&r,&r);
            for i in 0..n{p[i]=r[i]+p[i]*(next/rr);}
            rr=next;
            it+=1;
        }
        if !rr.is_finite() || rr>threshold{return Err("implicit CG did not converge");}
        let mut next=Vec::with_capacity(n);
        for i in 0..n{
            let q=(Vec3::from_array(sim.mesh.vertices[i])+(v[i]+x[i])*h).to_array();
            if !q.iter().all(|v|v.is_finite()){return Err("non-finite state");}
            next.push(q);
        }
        sim.prev_positions=std::mem::replace(&mut sim.mesh.vertices,next);
        if self.thickness>0.{resolve_cloth_self_collision(sim,self.thickness);}
        for i in 0..n{
            vel[i]=(Vec3::from_array(sim.mesh.vertices[i])-Vec3::from_array(sim.prev_positions[i]))/h;
        }
        sim.mesh.analytical_source=None;
        sim.mesh.recompute_normals();
        Ok(it)
    }
}

/// Pressure per Blender SIM_mass_spring.cc. Gravity and acceleration are in solver units.
/// The caller supplies the Boyle-adjusted common pressure and initial/current volume ratio.
pub fn pressure(m:&Mesh, common:f64, density_kg_l:f64, ratio:f64, gravity:Vec3,
                acceleration:Vec3, group:Option<&[f64]>)->Result<Vec<[f64;3]>,&'static str>{
    let n=m.vertices.len();
    if group.is_some_and(|g|g.len()!=n || g.iter().any(|w|!(0. ..=1.).contains(w)))
        || ![common,density_kg_l,ratio].iter().all(|x|x.is_finite())
        || !gravity.to_array().iter().all(|x|x.is_finite())
        || !acceleration.to_array().iter().all(|x|x.is_finite()){return Err("invalid pressure data");}
    let hydrostatic=(density_kg_l*1000.).abs()>1e-6;
    let gradient=if hydrostatic{
        (if density_kg_l>0.{(gravity-acceleration)*ratio}else{gravity})*(density_kg_l*1000.)
    }else{Vec3::ZERO};
    let p:Vec<_>=m.vertices.iter().map(|&x|gradient.dot(Vec3::from_array(x))).collect();
    if !p.iter().all(|x|x.is_finite()){return Err("invalid hydrostatic gradient");}
    let mut tris=Vec::new();
    let (mut area,mut sum)=(0.,0.);
    for f in &m.faces{
        if f.vertices.len()<3 {continue;}
        for w in f.vertices[1..].windows(2){
            let t=[f.vertices[0],w[0],w[1]].map(|i|i as usize);
            if t.iter().any(|&i|i>=n){return Err("invalid pressure triangle");}
            if group.is_some_and(|g|t.iter().any(|&i|g[i]==0.)){continue;}
            let [a,b,c]=t.map(|i|Vec3::from_array(m.vertices[i]));
            let normal=(b-a).cross(c-a)*0.5;
            let s=t.iter().map(|&i|p[i]).sum::<f64>();
            sum+=s*normal.length()/3.;
            area+=normal.length();
            tris.push((t,normal,s));
        }
    }
    let base=if hydrostatic || common.abs()>1e-6{
        common-if area>0.{sum/area}else{0.}
    }else{0.};
    let mut force=vec![Vec3::ZERO;n];
    for (t,normal,s) in tris{
        for i in t{
            force[i]=force[i]+normal*((base+(s+p[i])*0.25)*group.map_or(1.,|g|g[i])/3.);
        }
    }
    Ok(force.into_iter().map(Vec3::to_array).collect())
}

/// Signed tetrahedral volume over Blender's pretriangulated corner triangles.
/// A triangle touching any zero-weight pressure vertex is skipped entirely;
/// partial weights do not scale its volume.
pub fn pressure_volume(mesh:&Mesh,group:Option<&[f64]>)->Result<f64,&'static str>{
    let n=mesh.vertices.len();
    if group.is_some_and(|g|g.len()!=n || g.iter().any(|w|!w.is_finite() || !(0. ..=1.).contains(w)))
        || mesh.vertices.iter().any(|v|v.iter().any(|x|!x.is_finite())){
        return Err("invalid pressure volume data");
    }
    let mut volume=0.;
    for f in &mesh.faces{
        if f.vertices.len()!=3{return Err("pressure volume requires triangular faces");}
        let t=[f.vertices[0],f.vertices[1],f.vertices[2]].map(|i|i as usize);
        if t.iter().any(|&i|i>=n){return Err("invalid pressure volume triangle");}
        if group.is_some_and(|g|t.iter().any(|&i|g[i]==0.)){continue;}
        let [a,b,c]=t.map(|i|Vec3::from_array(mesh.vertices[i]));
        volume+=a.dot(b.cross(c))/6.;
    }
    if !volume.is_finite(){return Err("invalid pressure volume");}
    Ok(volume)
}

/// Target-volume pressure wrapper for Blender's pretriangulated corner triangles.
/// This is not a complete cloth solver.
pub fn pressure_with_volume(m:&Mesh,initial_volume:f64,target_volume:Option<f64>,uniform:f64,factor:f64,density:f64,gravity:Vec3,acceleration:Vec3,group:Option<&[f64]>)->Result<Vec<[f64;3]>,&'static str>{
    if !initial_volume.is_finite() || !uniform.is_finite() || !factor.is_finite() || !density.is_finite()
        || target_volume.is_some_and(|v|!v.is_finite())
        || !gravity.to_array().iter().all(|x|x.is_finite())
        || !acceleration.to_array().iter().all(|x|x.is_finite()){
        return Err("invalid pressure volume data");
    }
    let current=pressure_volume(m,group)?;
    let initial=target_volume.unwrap_or(initial_volume);
    let ratio=if initial>1e-6{initial/current}else{1.};
    if (initial>1e-6 && current==0.) || !ratio.is_finite(){return Err("invalid pressure volume ratio");}
    let common=(uniform+if initial>1e-6{(ratio-1.).min(uniform.abs()+200.)}else{0.})*factor;
    pressure(m,common,density,ratio,gravity,acceleration,group)
}


#[cfg(test)]
mod tests{
    use super::*;
    #[test]
    fn stiff_pinned_spring(){
        let mut s=ClothSimulation::from_mesh(Mesh::new("spring",vec![[0.;3],[2.,0.,0.]],vec![]),[0],0.);
        s.gravity=[0.;3];
        let mut v=[Vec3::ZERO;2];
        let step=Step{dt:1.,mass:1.,drag:0.,thickness:0.,max_iterations:4};
        let links=[Spring{a:0,b:1,rest:1.,k:10000.,damping:2.}];
        assert_eq!(step.solve(&mut s,&mut v,&links,&[[0.;3];2]),Ok(1));
        assert_eq!(s.mesh.vertices[0],[0.;3]);
        assert!((s.mesh.vertices[1][0]-(2.-10000./10003.)).abs()<1e-12);
    }
    #[test]
    fn pressure_gradient_and_group(){
        let m=Mesh::create_box("cube",[2.;3]);
        let g=Vec3::new(0.,0.,-1.);
        let eval=|w|pressure(&m,0.,0.001,1.,g,Vec3::ZERO,w).unwrap();
        assert!((eval(None).iter().map(|v|v[2]).sum::<f64>()+8.).abs()<1e-12);
        assert_eq!(eval(Some(&[0.;8])),vec![[0.;3];8]);
    }
}
