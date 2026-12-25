//! Blender 5.2 SCULPT_OT_mask_filter mesh backend: explicit mask/visibility context.
use aether_geometry::Mesh;
use std::collections::BTreeSet;
#[derive(Clone, Copy, Debug,PartialEq,Eq)]
pub enum MaskFilter{Smooth,Sharpen,Grow,Shrink,ContrastIncrease,ContrastDecrease}
pub fn filter_mesh_mask(mesh:&Mesh,mask:&[f32],hide_vertices:&[bool],hide_faces:&[bool],mode:MaskFilter,iterations:usize,auto:bool)->Result<Vec<f32>,String>{
    let n=mesh.vertices.len();
    if mask.len()!=n||mask.iter().any(|v|!v.is_finite()||*v<0.||*v>1.)||(!hide_vertices.is_empty()&&hide_vertices.len()!=n)||
      (!hide_faces.is_empty()&&hide_faces.len()!=mesh.faces.len())||iterations>1000||mesh.faces.iter().any(|f|f.vertices.len()<3||f.vertices.iter().any(|&v|v as usize>=n)){return Err("invalid mask/filter context".into())}
    let count=if auto{n/50_000+1}else{iterations};
    if count==0||count>1000||count.checked_mul(n).is_none_or(|x|x>80_000_000){return Err("mask-filter work budget".into())}
    let mut adjacency=vec![BTreeSet::new();n];
    for(i,f)in mesh.faces.iter().enumerate(){if hide_faces.get(i)==Some(&true){continue}
        for j in 0..f.vertices.len(){let a=f.vertices[j]as usize;let b=f.vertices[(j+1)%f.vertices.len()]as usize;adjacency[a].insert(b);adjacency[b].insert(a);}}
    let mut prior=mask.to_vec();let mut next=prior.clone();
    for _ in 0..count{for(i,ring)in adjacency.iter().enumerate(){
        if hide_vertices.get(i)==Some(&true){next[i]=prior[i];continue}
        let v=prior[i];let avg=ring.iter().map(|&j|prior[j]).sum::<f32>()/(ring.len().max(1)as f32);
        next[i]=match mode{
            MaskFilter::Smooth=>v+(avg-v)*0.5,
            MaskFilter::Sharpen=>v+if v>0.5{0.05}else{-0.05}+(avg-v)*0.5,
            MaskFilter::Grow=>ring.iter().fold(v,|a,&j|a.max(prior[j])),
            MaskFilter::Shrink=>ring.iter().fold(v,|a,&j|a.min(prior[j])),
            MaskFilter::ContrastIncrease=>{let contrast=0.1f32;let gain=1./(1.-contrast);gain*v-gain*contrast*0.5},
            MaskFilter::ContrastDecrease=>{let contrast=-0.1f32;let gain=1.-contrast;gain*v-gain*contrast*0.5},
        }.clamp(0.,1.);}
        std::mem::swap(&mut prior,&mut next);
    }Ok(prior)
}
