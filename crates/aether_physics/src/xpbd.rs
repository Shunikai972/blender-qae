//! Weighted XPBD distance constraints with accumulated multipliers, swept external
//! surface collisions and positional vertex/triangle self-contact (bounded).
use super::{ClothSimulation,ForceField,dihedral::{DihedralBendConstraint,signed_dihedral_gradients,wrap}};
use aether_core::AetherError;
use aether_geometry::{Bvh,Mesh,TopologyGraph};
use aether_math::{Vec3,closest_point_on_triangle};
fn bad(s:&str)->AetherError{AetherError::InvalidInput(format!("XPBD: {s}"))}
fn finite(p:[f64;3])->bool{p.iter().all(|v|v.is_finite())}
#[derive(Clone,Copy,Debug)]
pub struct ClothStepSettings{pub dt:f64,pub substeps:usize,pub iterations:usize,pub thickness:f64,pub friction:f64,pub self_contact:bool}
impl Default for ClothStepSettings{fn default()->Self{Self{dt:1./24.,substeps:4,iterations:8,thickness:0.005,friction:0.1,self_contact:false}}}
#[derive(Clone,Debug)]
pub struct ClothStepReport{pub external_contacts:usize,pub self_contacts:usize,pub max_constraint_error:f64}
#[derive(Clone,Debug)]
pub struct ClothBendStepReport{pub step:ClothStepReport,pub max_dihedral_error_rad:f64,pub degenerate_hinge_visits:usize}
fn valid_mesh(m:&Mesh)->bool{m.vertices.iter().copied().all(finite)&&m.faces.iter().all(|f|f.vertices.iter().all(|&i|(i as usize)<m.vertices.len()))}
fn nearest_normal(bvh:&Bvh,mesh:&Mesh,p:Vec3,fallback:Vec3,closed:bool)->Option<(Vec3,Vec3,f64)>{
    let nearest=bvh.nearest_point(p)?;let q=Vec3::from_array(nearest.point);
    let mut normal=(p-q).try_normalize().unwrap_or(fallback);
    let mut dist=nearest.distance;
    if closed&&bvh.sample_sdf(mesh,p).inside==Some(true){normal=-normal;dist=-dist;}
    Some((q,normal,dist))
}
// Conservative advancement against a static triangle surface. Stop at contact,
// remove inward velocity and tangential friction. Closed starting penetrations are pushed out.
pub(crate) fn surface_contact(bvh:&Bvh,mesh:&Mesh,start:Vec3,end:Vec3,thickness:f64,closed:bool)->Option<(Vec3,Vec3)>{
    let delta=end-start;let len=delta.length();let fallback=(-delta).try_normalize().unwrap_or(Vec3::Z);
    let (q,n,d)=nearest_normal(bvh,mesh,start,fallback,closed)?;
    if d<thickness-1e-10{return Some((q+n*thickness,n))}
    // Permit a vertex exactly touching, and moving away from, the initial surface.
    let mut t=if d<=thickness+1e-10&&delta.dot(n)>=0.{(1e-5*thickness/len.max(1e-12)).min(1.)}else{0.};
    if len<1e-12{return None}
    for _ in 0..96{
        let p=start+delta*t;
        let nearest=bvh.nearest_point(p)?;let q=Vec3::from_array(nearest.point);let normal=(p-q).try_normalize().unwrap_or(fallback);
        let sep=nearest.distance-thickness;
        if sep<=1e-9 {
            if delta.dot(normal)< -1e-10{return Some((q+normal*thickness,normal))}
            t+=(thickness.max(1e-5)*0.05/len).min(1.);
        }else{t+=sep/len;}
        if t>=1.{break}
    }
    let (q,n,d)=nearest_normal(bvh,mesh,end,fallback,closed)?;
    if d<thickness{return Some((q+n*thickness,n))}
    // Conservative fallback if an almost tangential sweep exhausted its numerical iteration budget.
    if t<1.{let p=start+delta*t;let (q,n,_)=nearest_normal(bvh,mesh,p,fallback,closed)?;return Some((q+n*thickness,n))}
    None
}
fn weights(p:Vec3,a:Vec3,b:Vec3,c:Vec3)->Option<[f64;3]>{
    let v0=b-a;let v1=c-a;let v2=p-a;let aa=v0.dot(v0);let bb=v0.dot(v1);let cc=v1.dot(v1);let det=aa*cc-bb*bb;
    if det<=1e-20{return None}
    let y=(cc*v2.dot(v0)-bb*v2.dot(v1))/det;let z=(aa*v2.dot(v1)-bb*v2.dot(v0))/det;
    let x=(1.-y-z).clamp(0.,1.);let y=y.clamp(0.,1.);let z=z.clamp(0.,1.);let s=x+y+z;if s<=0.{return None}Some([x/s,y/s,z/s])
}
impl ClothSimulation{
    /// Validated transaction. inv_mass=0 pins optional vertices; existing pin flags
    /// override input mass. previous_positions is frame-displacement state, not per-substep.
    /// For variable frame durations supply the previous frame dt separately.
    pub fn step_xpbd(&mut self,settings:ClothStepSettings,previous_dt:f64,inv_mass:&[f64],forces:&[ForceField],collider:Option<&Mesh>)->Result<ClothStepReport,AetherError>{
        self.step_xpbd_with_dihedral(settings,previous_dt,inv_mass,forces,collider,&[]).map(|r|r.step)
    }
    /// Adds true signed-dihedral XPBD bending; callers should not simultaneously
    /// insert legacy opposite-vertex distance bending for the same hinges.
    pub fn step_xpbd_with_dihedral(&mut self,settings:ClothStepSettings,previous_dt:f64,inv_mass:&[f64],forces:&[ForceField],collider:Option<&Mesh>,bends:&[DihedralBendConstraint])->Result<ClothBendStepReport,AetherError>{
        let s=settings;let n=self.mesh.vertices.len();
        if bends.len()>32768||bends.len().checked_mul(s.substeps).and_then(|v|v.checked_mul(s.iterations)).is_none_or(|v|v>16_000_000)||bends.iter().any(|b|b.verts.iter().any(|&v|v>=n)||b.verts.iter().collect::<std::collections::BTreeSet<_>>().len()!=4||!b.rest_angle.is_finite()||b.rest_angle.abs()>std::f64::consts::PI||!b.compliance.is_finite()||b.compliance<0.){return Err(bad("invalid dihedral state/settings"))}
        if n>16384||!valid_mesh(&self.mesh)||self.prev_positions.len()!=n||!self.prev_positions.iter().copied().all(finite)||!finite(self.gravity)||self.ground_z.is_some_and(|x|!x.is_finite())||!(0.0..=1.).contains(&self.damping)||
            inv_mass.len()!=n||inv_mass.iter().any(|v|!v.is_finite()||*v<0.)||self.pinned.iter().any(|&v|v>=n)||
            self.constraints.iter().any(|c|c.a>=n||c.b>=n||c.a==c.b||!c.rest_length.is_finite()||c.rest_length<0.||!c.compliance.is_finite()||c.compliance<0.)||
            !s.dt.is_finite()||s.dt<=0.||!previous_dt.is_finite()||previous_dt<=0.||!(1..=64).contains(&s.substeps)||!(1..=128).contains(&s.iterations)||!s.thickness.is_finite()||s.thickness<=0.||!(0.0..=1.).contains(&s.friction){return Err(bad("invalid state/settings"))}
        if collider.is_some_and(|m|!valid_mesh(m)||m.vertices.len()>262144){return Err(bad("invalid collider"))}
        let triangles=self.mesh.triangulate().triangles;
        if s.self_contact&&n.checked_mul(triangles.len()).is_none_or(|k|k>2_000_000){return Err(bad("self-contact pair budget"))}
        let mut adjacent=vec![std::collections::BTreeSet::new();n];
        for &[a,b] in &self.mesh.edges{if a as usize>=n||b as usize>=n{return Err(bad("invalid edge"))}adjacent[a as usize].insert(b as usize);adjacent[b as usize].insert(a as usize);}
        let col=collider.map(|m|(m,Bvh::from_mesh(m),TopologyGraph::from_mesh(m).is_watertight_manifold()));
        let mut stage=self.clone();let mass:Vec<_>=inv_mass.iter().enumerate().map(|(i,&w)|if stage.pinned.contains(&i){0.}else{w}).collect();
        let mut p:Vec<_>=stage.mesh.vertices.iter().copied().map(Vec3::from_array).collect();
        let mut vel:Vec<_>=p.iter().zip(&stage.prev_positions).enumerate().map(|(i,(&x,&q))|if mass[i]>0.{(x-Vec3::from_array(q))/previous_dt}else{Vec3::ZERO}).collect();
        let sub=s.dt/s.substeps as f64;let damping=stage.damping.powf(1./s.substeps as f64);let g=Vec3::from_array(stage.gravity);
        let mut external_contacts=0;let mut self_contacts=0;let mut degenerate_hinge_visits=0usize;
        for _ in 0..s.substeps{
            let before=p.clone();let mut normals=vec![None;n];
            for i in 0..n{if mass[i]==0.{continue}
                let a=forces.iter().fold(g,|a,f|a+f.evaluate_accel(p[i]));vel[i]=vel[i]*damping+a*sub;p[i]=p[i]+vel[i]*sub;
                if let Some((m,b,closed))=&col{if let Some((q,normal))=surface_contact(b,m,before[i],p[i],s.thickness,*closed){p[i]=q;normals[i]=Some(normal);external_contacts+=1;}}
            }
            let mut lambda=vec![0.;stage.constraints.len()];let mut bend_lambda=vec![0.;bends.len()];
            for _ in 0..s.iterations{
                for (j,c) in stage.constraints.iter().enumerate(){
                    let a=c.a;let b=c.b;let d=p[b]-p[a];let len=d.length();let w=mass[a]+mass[b];if len<1e-12||w==0.{continue}
                    let alpha=c.compliance/(sub*sub);let dl=(-(len-c.rest_length)-alpha*lambda[j])/(w+alpha);lambda[j]+=dl;
                    let grad=d/len;p[a]=p[a]-grad*(mass[a]*dl);p[b]=p[b]+grad*(mass[b]*dl);
                }
                for (j,b) in bends.iter().enumerate(){
                    let Some((theta,gr))=signed_dihedral_gradients(b.verts.map(|i|p[i].to_array()))else{degenerate_hinge_visits+=1;continue};
                    let grads=gr.map(Vec3::from_array);let alpha=b.compliance/(sub*sub);
                    let w=(0..4).map(|k|mass[b.verts[k]]*grads[k].dot(grads[k])).sum::<f64>();
                    if w<=1e-20{continue}
                    let dl=(-wrap(theta-b.rest_angle)-alpha*bend_lambda[j])/(w+alpha);bend_lambda[j]+=dl;
                    for k in 0..4{let i=b.verts[k];p[i]=p[i]+grads[k]*(mass[i]*dl);}
                }
                // Vertex-face contact on nonincident triangles. This is a positional
                // approximation, not continuous edge/edge collision.
                if s.self_contact{
                    for i in 0..n{for tri in &triangles{
                        let [a,b,c]=tri.map(|x|x as usize);if [a,b,c].contains(&i){continue}
                        // Exclude one-ring faces (structural neighbors).
                        if [a,b,c].iter().any(|v|adjacent[i].contains(v)){continue}
                        let q=closest_point_on_triangle(p[i],p[a],p[b],p[c]);let d=p[i]-q;let l=d.length();if l>=s.thickness{continue}
                        let Some(w)=weights(q,p[a],p[b],p[c])else{continue};let Some(nm)=d.try_normalize().or_else(||(p[b]-p[a]).cross(p[c]-p[a]).try_normalize())else{continue};
                        let ids=[a,b,c];let total=mass[i]+(0..3).map(|k|mass[ids[k]]*w[k]*w[k]).sum::<f64>();if total==0.{continue}
                        let c=(s.thickness-l)/total;p[i]=p[i]+nm*(c*mass[i]);for k in 0..3{p[ids[k]]=p[ids[k]]-nm*(c*mass[ids[k]]*w[k]);}self_contacts+=1;
                    }}
                }
                for i in 0..n{if mass[i]==0.{continue}
                    if let Some(z)=stage.ground_z{if p[i].z<z+s.thickness{p[i].z=z+s.thickness;normals[i]=Some(Vec3::Z);external_contacts+=1;}}
                    if let Some((m,b,closed))=&col{if let Some((q,normal,d))=nearest_normal(b,m,p[i],Vec3::Z,*closed){if d<s.thickness{p[i]=q+normal*s.thickness;normals[i]=Some(normal);external_contacts+=1;}}}
                }
            }
            for i in 0..n{if mass[i]==0.{continue}vel[i]=(p[i]-before[i])/sub;
                if let Some(nm)=normals[i]{let vn=vel[i].dot(nm);let tangent=vel[i]-nm*vn;vel[i]=tangent*(1.-s.friction)+nm*vn.max(0.);}
                if !finite(p[i].to_array())||!finite(vel[i].to_array()){return Err(bad("unstable solver"))}
            }
        }
        for i in 0..n{stage.mesh.vertices[i]=p[i].to_array();stage.prev_positions[i]=(p[i]-vel[i]*s.dt).to_array()}
        stage.mesh.recompute_normals();stage.frame=stage.frame.checked_add(1).ok_or_else(||bad("frame overflow"))?;
        let mut max_dihedral_error_rad: f64=0.;
        for b in bends{if let Some((theta,_))=signed_dihedral_gradients(b.verts.map(|i|p[i].to_array())){max_dihedral_error_rad=max_dihedral_error_rad.max(wrap(theta-b.rest_angle).abs());}else{degenerate_hinge_visits+=1;}}
        let error=stage.validate().max_constraint_error_m;*self=stage;
        Ok(ClothBendStepReport{step:ClothStepReport{external_contacts,self_contacts,max_constraint_error:error},max_dihedral_error_rad,degenerate_hinge_visits})
    }
}
