//! Checked deformation bindings. Convex/interior cages use positive maximum-
//! entropy coordinates with linear precision, not Blender's harmonic voxel bind.
use aether_geometry::{Mesh,Bvh,TopologyGraph};
use aether_math::Vec3;
fn finite(m:&Mesh)->bool{m.vertices.iter().flatten().all(|v|v.is_finite())&&m.faces.iter().all(|f|f.vertices.len()>=3&&f.vertices.iter().all(|&v|(v as usize)<m.vertices.len()))}
fn topology(m:&Mesh)->Vec<Vec<u32>>{m.faces.iter().map(|f|f.vertices.clone()).collect()}
fn solve(a:[[f64;3];3],b:Vec3)->Option<Vec3>{
    let [x,y,z]=a.map(Vec3::from_array);let det=x.dot(y.cross(z));if det.abs()<1e-14*x.length()*y.length()*z.length()||!det.is_finite(){return None}
    Some((y.cross(z)*b.x+z.cross(x)*b.y+x.cross(y)*b.z)/det)
}
#[derive(Clone,Debug)]
pub struct CageBinding{pub weights:Vec<Vec<f64>>,rest:Vec<[f64;3]>,faces:Vec<Vec<u32>>,n_vertices:usize,driver_rest:Vec<[f64;3]>,}
fn boundary_weights(p:Vec3,pts:&[Vec3],tri:[u32;3])->Result<Vec<f64>,String>{
    let [a,b,c]=tri.map(|i|pts[i as usize]);let u=b-a;let v=c-a;let n=u.cross(v);let d=n.length_sq();if d<=1e-30{return Err("degenerate boundary triangle".into())}
    let k=(p-a).cross(v).dot(n)/d;let l=u.cross(p-a).dot(n)/d;let mut w=vec![0.;pts.len()];
    for(i,x)in tri.into_iter().zip([1.-k-l,k,l]){w[i as usize]=x.clamp(0.,1.);}let sum=w.iter().sum::<f64>();for x in &mut w{*x/=sum}Ok(w)
}
pub fn bind_affine_cage(mesh:&Mesh,cage:&Mesh,power:f64)->Result<CageBinding,String>{
    if !finite(mesh)||!finite(cage)||!power.is_finite()||power<0.||cage.vertices.len()<4||mesh.vertices.len().saturating_mul(cage.vertices.len())>8_000_000{return Err("invalid cage/mesh or budget".into())}
    let graph=TopologyGraph::from_mesh(cage);
    if !graph.is_watertight_manifold()||graph.connected_components!=1{return Err("cage must be one closed consistently-wound manifold".into())}
    let pts:Vec<_>=cage.vertices.iter().copied().map(Vec3::from_array).collect();let source=Bvh::from_mesh(cage);let tris=cage.triangulate();
    let mut weights=vec![];
    for &p in &mesh.vertices{let p=Vec3::from_array(p);
        let hit=source.nearest_point(p).ok_or("cage surface missing")?;
        let scale=pts.iter().map(|&v|v.distance(p)).fold(0.,f64::max);if scale<1e-12{return Err("collapsed cage".into())}
        if hit.distance<=scale*1e-10{weights.push(boundary_weights(Vec3::from_array(hit.point),&pts,tris.triangles[hit.tri_index as usize])?);continue}
        if source.sample_sdf(cage,p).inside!=Some(true){return Err("mesh vertex outside cage".into())}
        let d:Vec<_>=pts.iter().map(|&v|(v-p)/scale).collect();let prior:Vec<_>=d.iter().map(|v|-power*v.length().max(1e-12).ln()).collect();
        let stats=|lambda:Vec3|{let log:Vec<_>=d.iter().zip(&prior).map(|(&v,&w)|v.dot(lambda)+w).collect();let m=log.iter().copied().fold(f64::NEG_INFINITY,f64::max);
            let mut w:Vec<_>=log.iter().map(|x|(x-m).exp()).collect();let sum=w.iter().sum::<f64>();for x in &mut w{*x/=sum}
            let mu=d.iter().zip(&w).fold(Vec3::ZERO,|a,(&v,&x)|a+v*x);(w,mu,m+sum.ln())};
        let mut lambda=Vec3::ZERO;let mut found=None;
        for _ in 0..96{let (w,mu,f)=stats(lambda);if mu.length()<1e-11{found=Some(w);break}
            let mut cov=[[0.;3];3];for(&v,&w)in d.iter().zip(&w){let q=(v-mu).to_array();for i in 0..3{for j in 0..3{cov[i][j]+=w*q[i]*q[j]}}}
            let step=solve(cov,mu).ok_or("cage precision system singular")?;let mut ok=false;
            for k in 0..18{let t=0.5f64.powi(k);let new=lambda-step*t;let(_,_,fc)=stats(new);if fc<f || (fc-f).abs()<1e-13&&mu.length()<1e-7{lambda=new;ok=true;break}}
            if !ok{break}
        }
        let w=found.ok_or("cage coordinate solve failed to converge")?;
        if w.iter().any(|w|!w.is_finite()||*w<0.){return Err("invalid cage weights".into())}weights.push(w);
    }
    Ok(CageBinding{weights,rest:mesh.vertices.clone(),faces:topology(cage),n_vertices:cage.vertices.len(),driver_rest:cage.vertices.clone()})
}
pub fn deform_affine_cage(mesh:&Mesh,cage:&Mesh,bind:&CageBinding,strength:f64)->Result<Mesh,String>{
    if !strength.is_finite()||!finite(mesh)||!finite(cage)||mesh.vertices!=bind.rest||cage.vertices.len()!=bind.n_vertices||topology(cage)!=bind.faces||bind.weights.len()!=mesh.vertices.len(){return Err("stale cage binding or invalid strength/data".into())}
    let mut m=mesh.clone();
    for(i,p)in m.vertices.iter_mut().enumerate(){let mut delta=Vec3::ZERO;for(j,&w)in bind.weights[i].iter().enumerate(){delta=delta+(Vec3::from_array(cage.vertices[j])-Vec3::from_array(bind.driver_rest[j]))*w;}
        *p=(Vec3::from_array(*p)+delta*strength).to_array();}
    m.recompute_normals();m.analytical_source=None;Ok(m)
}
#[derive(Clone,Debug)]pub struct TriangleSurfaceBind{vertices:Vec<([u32;3],[f64;3],f64)>,faces:Vec<Vec<u32>>,source:Vec<[f64;3]>,n_vertices:usize}
pub fn bind_triangle_surface(mesh:&Mesh,target:&Mesh)->Result<TriangleSurfaceBind,String>{
    if !finite(mesh)||!finite(target)||target.faces.is_empty(){return Err("invalid target".into())}
    let tris=target.triangulate();let bvh=Bvh::from_mesh(target);let mut vertices=vec![];
    for &p in &mesh.vertices{let p=Vec3::from_array(p);let hit=bvh.nearest_point(p).ok_or("no nearest triangle")?;
        let ids=tris.triangles[hit.tri_index as usize];let[a,b,c]=ids.map(|j|Vec3::from_array(target.vertices[j as usize]));
        let u=b-a;let v=c-a;let n=u.cross(v);let dd=n.length_sq();if dd<1e-30{return Err("degenerate target triangle".into())}
        // Project to full triangle plane, including tangential extrapolation near an open boundary.
        let k=(p-a).cross(v).dot(n)/dd;let l=u.cross(p-a).dot(n)/dd;let h=(p-a).dot(n/dd.sqrt());
        vertices.push((ids,[1.-k-l,k,l],h));}
    Ok(TriangleSurfaceBind{vertices,faces:topology(target),source:mesh.vertices.clone(),n_vertices:target.vertices.len()})
}
pub fn deform_triangle_surface(mesh:&Mesh,target:&Mesh,bind:&TriangleSurfaceBind,strength:f64)->Result<Mesh,String>{
    if !finite(mesh)||!finite(target)||!strength.is_finite()||mesh.vertices!=bind.source||target.vertices.len()!=bind.n_vertices||topology(target)!=bind.faces{return Err("stale surface binding".into())}
    let mut m=mesh.clone();
    for (p,(tri,w,h))in m.vertices.iter_mut().zip(&bind.vertices){let[a,b,c]=tri.map(|j|Vec3::from_array(target.vertices[j as usize]));
        let n=(b-a).cross(c-a).try_normalize().ok_or("deformed triangle degenerate")?;let q=a*w[0]+b*w[1]+c*w[2]+n*(*h);
        *p=(Vec3::from_array(*p)*(1.-strength)+q*strength).to_array();}
    m.analytical_source=None;m.recompute_normals();Ok(m)
}
