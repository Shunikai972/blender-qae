//! Source-aware acceptance. A lower disagreement count cannot hide a distortion.
use super::*;
fn center(m:&Mesh,f:&Face)->Vec3{f.vertices.iter().map(|&i|Vec3::from_array(m.vertices[i as usize])).fold(Vec3::ZERO,|a,b|a+b)/f.vertices.len()as f64}
pub(super) fn newell(m:&Mesh,face:usize)->Vec3{
    let f=&m.faces[face];let mid=center(m,f);let p:Vec<_>=f.vertices.iter().map(|&v|Vec3::from_array(m.vertices[v as usize])-mid).collect();
    (0..p.len()).fold(Vec3::ZERO,|a,j|a+p[j].cross(p[(j+1)%p.len()])).normalize()
}
pub(super) fn normal_disagreements(src:&Mesh,output:&Mesh)->usize{
    let bvh=Bvh::from_mesh(src);
    output.faces.iter().enumerate().filter(|(fi,f)|{
        let n=newell(output,*fi);bvh.nearest_point(center(output,f)).is_some_and(|h|n.dot(newell(src,h.face_index as usize))<0.)
    }).count()
}
fn samples(m:&Mesh)->Vec<Vec3>{
    let p:Vec<_>=m.vertices.iter().copied().map(Vec3::from_array).collect();let mut out=p.clone();
    for &[a,b]in &m.edges{out.push((p[a as usize]+p[b as usize])*0.5)}
    for f in &m.faces{out.push(center(m,f));for j in 1..f.vertices.len()-1{out.push((p[f.vertices[0]as usize]+p[f.vertices[j]as usize]+p[f.vertices[j+1]as usize])/3.)}}
    out
}
fn distance(a:&Mesh,b:&Mesh)->f64{
    let bvh=Bvh::from_mesh(b);samples(a).into_iter().map(|p|bvh.nearest_point(p).map_or(f64::INFINITY,|h|h.distance)).fold(0.,f64::max)
}
fn aspect(m:&Mesh)->[f64;3]{
    let mut r=vec![];for f in &m.faces{let p:Vec<_>=f.vertices.iter().map(|&v|Vec3::from_array(m.vertices[v as usize])).collect();
        let lens:Vec<_>=(0..p.len()).map(|i|p[i].distance(p[(i+1)%p.len()])).collect();r.push(lens.iter().copied().fold(0.,f64::max)/lens.into_iter().fold(f64::INFINITY,f64::min));}
    if r.is_empty(){return [f64::INFINITY;3]}r.sort_by(f64::total_cmp);[r.iter().sum::<f64>()/r.len()as f64,r[(r.len()-1)*95/100],*r.last().unwrap()]
}
pub(super) fn accept(source:&Mesh,base:&Mesh,candidate:&Mesh,target:usize)->bool{
    let old=normal_disagreements(source,base);let new=normal_disagreements(source,candidate);
    if new>=old||candidate.faces.len().abs_diff(target)>base.faces.len().abs_diff(target){return false}
    let a=crate::TopologyGraph::from_mesh(base);let b=crate::TopologyGraph::from_mesh(candidate);
    if !b.is_watertight_manifold()||a.connected_components!=b.connected_components||a.euler_characteristic!=b.euler_characteristic{return false}
    let ar=source.surface_area();let vol=source.signed_volume().abs();let epsilon=ar.sqrt()*1e-7;
    // Bidirectional sampled deviation independently checked; no improvement if distortion rises.
    if distance(source,candidate)>distance(source,base)+epsilon||distance(candidate,source)>distance(base,source)+epsilon{return false}
    if (candidate.surface_area()-ar).abs()>(base.surface_area()-ar).abs()+1e-7*ar||
       (candidate.signed_volume().abs()-vol).abs()>(base.signed_volume().abs()-vol).abs()+1e-7*vol{return false}
    let old=aspect(base);let new=aspect(candidate);(0..3).all(|i|new[i]<=old[i]+1e-7)
}
