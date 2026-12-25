//! Adaptive triangle topology editing with explicit coordinates, mask and detail.
//! This is an independent bounded split/collapse kernel, not PBVH's scheduler.
use aether_geometry::{Mesh,canon_edge,build_edge_to_faces,edit_provenance::{Blend,DerivedFace,MeshAncestry,rebuild}};
use aether_math::Vec3;
use std::collections::{BTreeMap,BTreeSet};
use crate::{SculptStrokeParams,apply_sculpt_stroke};
#[derive(Clone,Copy,Debug)]pub struct DetailOptions{pub center:[f64;3],pub radius:f64,pub edge_length:f64,pub passes:usize,pub collapse:bool,pub symmetry:[bool;3]}
pub struct DetailResult{pub mesh:Mesh,pub mask:Vec<f32>,pub splits:usize,pub collapses:usize}
fn point(i:u32)->Blend{Blend::one(i as usize)}
fn identity(m:&Mesh)->MeshAncestry{MeshAncestry{point:(0..m.vertices.len()).map(Blend::one).collect(),face:vec![],extra_edges:vec![]}}
fn apply(src:&Mesh,mask:&[f32],a:&MeshAncestry)->Result<(Mesh,Vec<f32>),String>{
    let out=rebuild(src,a)?;let w=a.point.iter().map(|b|b.0.iter().map(|&(i,w)|mask[i]as f64*w).sum::<f64>()as f32).collect();Ok((out,w))
}
fn inside(p:Vec3,o:DetailOptions)->bool{
    let mut q=p.to_array();let mut c=o.center;for i in 0..3{if o.symmetry[i]{q[i]=q[i].abs();c[i]=c[i].abs()}}
    Vec3::from_array(q).distance_sq(Vec3::from_array(c))<=o.radius*o.radius
}
fn normal(m:&Mesh,t:[u32;3])->Vec3{let[a,b,c]=t.map(|i|Vec3::from_array(m.vertices[i as usize]));(b-a).cross(c-a)}
fn triangulate(m:&Mesh,mask:&[f32])->Result<(Mesh,Vec<f32>),String>{
    let mut a=identity(m);for (fi,f) in m.faces.iter().enumerate(){if f.vertices.len()>3{
        let n=Vec3::from_array(m.face_normals[fi]);let v=&f.vertices;let p:Vec<_>=v.iter().map(|&i|Vec3::from_array(m.vertices[i as usize])).collect();
        if (0..v.len()).any(|j|(p[j]-p[(j+v.len()-1)%v.len()]).cross(p[(j+1)%v.len()]-p[j]).dot(n)<=0.){return Err("dyntopo needs convex or triangulated input".into())}
    }
    for j in 1..f.vertices.len()-1{let k=[0,j,j+1];a.face.push(DerivedFace{source:fi,vertices:k.map(|j|f.vertices[j]).to_vec(),corners:k.map(Blend::one).to_vec()});}}
    let inc=build_edge_to_faces(m);for &e in &m.edges{if !inc.contains_key(&e){return Err("dyntopo requires a surface, not wire edges".into())}}
    apply(m,mask,&a)
}
fn split(m:&Mesh,mask:&[f32],o:DetailOptions,max_edge:f64)->Result<(Mesh,Vec<f32>,usize),String>{
    let mut a=identity(m);let mut edges=BTreeMap::new();let co=|i:u32|Vec3::from_array(m.vertices[i as usize]);
    for &[v,w]in &m.edges{let p=co(v);let q=co(w);if mask[v as usize]>=0.999&&mask[w as usize]>=0.999{continue}
        if p.distance(q)>max_edge && inside((p+q)*0.5,o){
            let id=a.point.len()as u32;a.point.push(Blend::pair(v as usize,w as usize,0.5));edges.insert(canon_edge(v,w),id);
        }}
    if edges.is_empty(){return Ok((m.clone(),mask.to_vec(),0))}
    if a.point.len()>250_000{return Err("dyntopo point budget".into())}
    for(fi,f)in m.faces.iter().enumerate(){let v=&f.vertices;let mids:[Option<u32>;3]=std::array::from_fn(|j|edges.get(&canon_edge(v[j],v[(j+1)%3])).copied());
        let mut corners=BTreeMap::new();for(j,&i)in v.iter().enumerate(){corners.insert(i,Blend::one(j));if let Some(mid)=mids[j]{corners.insert(mid,Blend::pair(j,(j+1)%3,0.5));}}
        let mut tri=vec![];let count=mids.iter().flatten().count();
        if count==0{tri.push([v[0],v[1],v[2]]);}else if count==3{
            let [x,y,z]=mids.map(Option::unwrap);tri.extend([[v[0],x,z],[v[1],y,x],[v[2],z,y],[x,y,z]]);
        }else if count==1{let j=mids.iter().position(Option::is_some).unwrap();let [p,q,r]=[v[j],v[(j+1)%3],v[(j+2)%3]];let x=mids[j].unwrap();tri.extend([[p,x,r],[x,q,r]]);
        }else{
            let j=(mids.iter().position(Option::is_none).unwrap()+1)%3;let(p,q,r)=(v[j],v[(j+1)%3],v[(j+2)%3]);let(x,y)=(mids[j].unwrap(),mids[(j+1)%3].unwrap());
            tri.push([x,q,y]);if co(p).distance_sq(Vec3::from_array(a.point[y as usize].position(m)))<co(r).distance_sq(Vec3::from_array(a.point[x as usize].position(m))){tri.extend([[p,x,y],[p,y,r]])}else{tri.extend([[p,x,r],[x,y,r]])}
        }
        for t in tri{a.face.push(DerivedFace{source:fi,vertices:t.to_vec(),corners:t.iter().map(|i|corners[i].clone()).collect()})}
    }
    let(m,mask)=apply(m,mask,&a)?;Ok((m,mask,edges.len()))
}
fn collapse(m:&Mesh,mask:&[f32],o:DetailOptions,min_edge:f64)->Result<(Mesh,Vec<f32>,usize),String>{
    // Avoid asymmetric contractions by default when explicit brush symmetry is used.
    // Split phase itself applies the same deterministic detail test to all mirrored regions.
    if o.symmetry.contains(&true){return Ok((m.clone(),mask.to_vec(),0))}
    let inc=build_edge_to_faces(m);let mut adj=vec![BTreeSet::new();m.vertices.len()];let mut fs=vec![vec![];m.vertices.len()];let mut boundary=vec![false;m.vertices.len()];
    for (&[a,b],list) in &inc{adj[a as usize].insert(b);adj[b as usize].insert(a);
        if list.len()!=2||m.faces[list[0]as usize].material_index!=m.faces[list[1]as usize].material_index||Vec3::from_array(m.face_normals[list[0]as usize]).dot(Vec3::from_array(m.face_normals[list[1]as usize]))<std::f64::consts::FRAC_1_SQRT_2{
            boundary[a as usize]=true;boundary[b as usize]=true;}}
    for(fi,f)in m.faces.iter().enumerate(){for &v in &f.vertices{fs[v as usize].push(fi)}}
    let co=|i:u32|Vec3::from_array(m.vertices[i as usize]);let mut choices=vec![];for &[v,w]in inc.keys(){
        if boundary[v as usize]||boundary[w as usize]||mask[v as usize]>=0.999||mask[w as usize]>=0.999||!inside((co(v)+co(w))*0.5,o){continue}
        let d=co(v).distance(co(w));if d<min_edge{choices.push((d,v,w))}}
    choices.sort_by(|x,y|x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)).then(x.2.cmp(&y.2)));
    let mut claimed=vec![false;m.vertices.len()];let mut mapped:Vec<_>=(0..m.vertices.len()as u32).collect();let mut selected=BTreeMap::new();
    for(_,v,w)in choices{let(a,b)=(v as usize,w as usize);if claimed[a]||claimed[b]||adj[a].iter().chain(&adj[b]).any(|&v|claimed[v as usize]){continue}
        if adj[a].intersection(&adj[b]).count()!=2{continue}
        let p=(co(v)+co(w))*0.5;let mut unique=BTreeSet::new();let mut valid=true;
        for &fi in fs[a].iter().chain(&fs[b]){let t:[u32;3]=m.faces[fi].vertices.clone().try_into().unwrap();if t.contains(&v)&&t.contains(&w){continue}
            let mut k=t.map(|i|if i==w{v}else{i});k.sort_unstable();if !unique.insert(k){valid=false;break}
            let[x,y,z]=t.map(|i|if i==v||i==w{p}else{co(i)});let n=(y-x).cross(z-x);
            if n.length_sq()<1e-24||n.dot(normal(m,t))<=1e-10*n.length()*normal(m,t).length(){valid=false;break}}
        if !valid||unique.is_empty(){continue}mapped[b]=v;selected.insert(v,w);claimed[a]=true;claimed[b]=true;
        for &i in adj[a].iter().chain(&adj[b]){claimed[i as usize]=true}
    }
    if selected.is_empty(){return Ok((m.clone(),mask.to_vec(),0))}
    let mut r=MeshAncestry{point:vec![],face:vec![],extra_edges:vec![]};let mut compact=BTreeMap::new();for i in 0..mapped.len(){if mapped[i]!=i as u32{continue}
        compact.insert(i as u32,r.point.len()as u32);r.point.push(selected.get(&(i as u32)).map_or(point(i as u32),|&j|Blend::pair(i,j as usize,0.5)));}
    for(fi,f)in m.faces.iter().enumerate(){let v:Vec<_>=f.vertices.iter().map(|&i|compact[&mapped[i as usize]]).collect();if v.iter().copied().collect::<BTreeSet<_>>().len()!=3{continue}
        r.face.push(DerivedFace{source:fi,vertices:v,corners:(0..3).map(Blend::one).collect()});}
    let(mesh,mask)=apply(m,mask,&r)?;Ok((mesh,mask,selected.len()))
}
pub fn adaptive_detail(mesh:&Mesh,mask:&[f32],o:DetailOptions)->Result<DetailResult,String>{
    adaptive_thresholds(mesh,mask,o,o.edge_length*1.3333333333,o.edge_length*0.65)
}
/// Blender constant-detail operator converts resolution and uniform object scale to
/// max edge length, with min length 0.4*max (sculpt_detail.cc, sculpt_dyntopo.hh).
/// This uses AETHER's independent conforming split/collapse scheduler, not PBVH.
pub fn adaptive_detail_constant(mesh:&Mesh,mask:&[f32],resolution:f64,object_scale:f64,passes:usize)->Result<DetailResult,String>{
    if !resolution.is_finite()||resolution<=0.||!object_scale.is_finite()||object_scale<=0.{return Err("invalid constant detail resolution/scale".into())}
    let maximum=1./(resolution*object_scale);
    let radius=mesh.vertices.iter().map(|&v|Vec3::from_array(v).length()).fold(0.,f64::max)+maximum;
    let o=DetailOptions{center:[0.;3],radius,edge_length:maximum,passes,collapse:true,symmetry:[false;3]};
    adaptive_thresholds(mesh,mask,o,maximum,maximum*0.4)
}
fn adaptive_thresholds(mesh:&Mesh,mask:&[f32],o:DetailOptions,max_edge:f64,min_edge:f64)->Result<DetailResult,String>{
    if mesh.faces.is_empty()||mesh.vertices.len()>250_000||mesh.faces.len()>250_000||mesh.vertices.iter().flatten().any(|v|!v.is_finite())||
        mesh.faces.iter().any(|f|f.vertices.len()<3||f.vertices.iter().any(|&v|v as usize>=mesh.vertices.len()))||
        mask.len()!=mesh.vertices.len()||mask.iter().any(|w|!w.is_finite()||*w<0.||*w>1.)||o.center.iter().any(|x|!x.is_finite())||
        !o.radius.is_finite()||o.radius<=0.||!o.edge_length.is_finite()||o.edge_length<=1e-12||o.passes==0||o.passes>12{return Err("invalid detail inputs".into())}
    let(mut mesh,mut mask)=triangulate(mesh,mask)?;let mut splits=0;let mut collapses=0;
    for _ in 0..o.passes{let(m,w,s)=split(&mesh,&mask,o,max_edge)?;mesh=m;mask=w;splits+=s;
        let mut c=0;if o.collapse{let(m,w,n)=collapse(&mesh,&mask,o,min_edge)?;mesh=m;mask=w;c=n;collapses+=c}
        if s==0 && c==0{break}}
    Ok(DetailResult{mesh,mask,splits,collapses})
}
/// Sample a stroke at constant arc-distance, returning a fresh result (cancel
/// can discard it). Apply symmetry and brush semantics through native dab code.
pub fn stroke_path(mesh:&Mesh,mask:&[f32],params:&SculptStrokeParams,path:&[[f64;3]],spacing:f64)->Result<(Mesh,Vec<f32>,usize),String>{
    if path.is_empty()||path.iter().flatten().any(|p|!p.is_finite())||!spacing.is_finite()||spacing<=0.||mask.len()!=mesh.vertices.len()||
        !params.radius.is_finite()||params.radius<=0.||!params.strength.is_finite(){return Err("invalid stroke inputs".into())}
    let mut out=mesh.clone();let mut mask=mask.to_vec();let mut p=params.clone();p.center=path[0];let mut dabs=1;apply_sculpt_stroke(&mut out,&mut mask,&p);
    let mut carry=spacing;
    for w in path.windows(2){let a=Vec3::from_array(w[0]);let d=Vec3::from_array(w[1])-a;let l=d.length();if l<=1e-14{continue}
        while carry<=l{if dabs>=8192{return Err("stroke dab budget exceeded".into())}p.center=(a+d*(carry/l)).to_array();apply_sculpt_stroke(&mut out,&mut mask,&p);dabs+=1;carry+=spacing}
        carry-=l;
    }
    Ok((out,mask,dabs))
}
