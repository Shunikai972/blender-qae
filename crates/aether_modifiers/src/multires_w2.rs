//! Control-level multires hierarchy. Residuals are object-space vertex offsets;
//! this is distinct from Blender's tangent-space per-corner GridPaint storage.
use aether_geometry::{Mesh,canon_edge,edit_provenance::{Blend,DerivedFace,MeshAncestry,rebuild}};
use crate::{apply_subsurf_catmull_clark,ModifierSpec};
use std::collections::BTreeMap;
fn same_topology(a:&Mesh,b:&Mesh)->bool{a.vertices.len()==b.vertices.len()&&a.faces.len()==b.faces.len()&&a.faces.iter().zip(&b.faces).all(|(f,g)|f.vertices==g.vertices)}
fn validate(m:&Mesh)->Result<(),String>{if m.vertices.iter().flatten().any(|v|!v.is_finite())||m.vertices.len()>250_000||m.faces.len()>250_000||m.faces.iter().any(|f|f.vertices.len()<3||f.vertices.iter().any(|&v|v as usize>=m.vertices.len())){Err("invalid control mesh".into())}else{Ok(())}}
/// One native Catmull-Clark control step; preserve fields with face-varying linear UVs.
pub fn subdivide_control_with_attributes(m:&Mesh)->Result<Mesh,String>{
    validate(m)?;
    let mut a=MeshAncestry{point:(0..m.vertices.len()).map(Blend::one).collect(),face:vec![],extra_edges:vec![]};
    let mut edge=BTreeMap::<[u32;2],u32>::new();let mut incidence=BTreeMap::<[u32;2],usize>::new();
    for f in &m.faces{
        let n=f.vertices.len();
        a.point.push(Blend(f.vertices.iter().map(|&i|(i as usize,1./n as f64)).collect()));
        for j in 0..n{let e=canon_edge(f.vertices[j],f.vertices[(j+1)%n]);*incidence.entry(e).or_default()+=1;}
    }
    if incidence.values().any(|&v|v>2)||m.edges.iter().any(|&[a,b]|!incidence.contains_key(&canon_edge(a,b))){return Err("non-manifold/wire control mesh context unsupported".into())}
    for &[a0,b]in incidence.keys(){edge.insert([a0,b],a.point.len()as u32);a.point.push(Blend::pair(a0 as usize,b as usize,0.5));}
    let base=m.vertices.len()as u32;
    for (fi,f) in m.faces.iter().enumerate(){let n=f.vertices.len();let center=Blend((0..n).map(|j|(j,1./n as f64)).collect());
        for i in 0..n{let j=(i+1)%n;let k=(i+n-1)%n;let [v,w,h]=[f.vertices[i],f.vertices[j],f.vertices[k]];
            a.face.push(DerivedFace{source:fi,vertices:vec![v,edge[&canon_edge(v,w)],base+fi as u32,edge[&canon_edge(h,v)]],
                corners:vec![Blend::one(i),Blend::pair(i,j,0.5),center.clone(),Blend::pair(k,i,0.5)]});}}
    let mut merged=rebuild(m,&a)?;
    let (smoothed,_)=apply_subsurf_catmull_clark(m,1);
    if !same_topology(&merged,&smoothed){return Err("inconsistent Catmull-Clark map".into())}
    merged.vertices=smoothed.vertices;merged.recompute_normals();Ok(merged)
}
#[derive(Clone,Debug)]
pub struct MultiresControl{base:Mesh,details:Vec<Vec<[f64;3]>>}
impl MultiresControl{
    pub fn new(base:Mesh)->Result<Self,String>{validate(&base)?;if base.faces.is_empty(){return Err("multires base needs surface".into())}Ok(Self{base,details:vec![]})}
    pub fn levels(&self)->usize{self.details.len()}
    pub fn evaluate_control(&self,level:usize)->Result<Mesh,String>{
        if level>self.details.len(){return Err("multires level missing".into())}
        let mut out=self.base.clone();
        for detail in self.details.iter().take(level){out=subdivide_control_with_attributes(&out)?;
            if out.vertices.len()!=detail.len(){return Err("stale hierarchy".into())}
            for (p,d) in out.vertices.iter_mut().zip(detail){for k in 0..3{p[k]+=d[k]}}
            out.recompute_normals();}
        Ok(out)
    }
    pub fn add_level(&mut self)->Result<(),String>{if self.details.len()>=5{return Err("multires level budget exceeded".into())}
        let previous=self.evaluate_control(self.details.len())?;let next=subdivide_control_with_attributes(&previous)?;self.details.push(vec![[0.;3];next.vertices.len()]);Ok(())}
    pub fn replace_control_level(&mut self,level:usize,edited:&Mesh)->Result<(),String>{
        if level==0 || level>self.details.len(){return Err("edit a present nonzero subdivision level".into())}
        let before=self.evaluate_control(level)?;validate(edited)?;if !same_topology(&before,edited){return Err("topology changed during multires sculpt".into())}
        let planned:Vec<_>=self.details[level-1].iter().zip(before.vertices.iter().zip(&edited.vertices)).map(|(d,(a,b))|std::array::from_fn(|i|d[i]+b[i]-a[i])).collect();
        if planned.iter().flatten().any(|v|!v.is_finite()){return Err("nonfinite multires detail".into())}
        self.details[level-1]=planned;Ok(())
    }
    pub fn evaluate_surface(&self,level:usize)->Result<Mesh,String>{
        let mut current=self.evaluate_control(level)?;if level==0{return Ok(current)}
        current.vertices=apply_limit(&limit_stencils(&current)?,&current.vertices);current.recompute_normals();Ok(current)
    }
    /// Fit a displayed limit-surface edit by solving the linear limit stencil
    /// on the corresponding control points. Higher-level residuals stay stored.
    pub fn replace_surface_level(&mut self,level:usize,edited:&Mesh,tolerance:f64)->Result<(),String>{
        if level==0||level>self.details.len()||!tolerance.is_finite()||tolerance<=0.||tolerance>1e-3{return Err("invalid surface fit level or tolerance".into())}
        let mut control=self.evaluate_control(level)?;validate(edited)?;
        if !same_topology(&control,edited){return Err("surface topology differs".into())}
        let st=limit_stencils(&control)?;
        // CGLS on the normal system, using the sparse actual limit stencil and its transpose.
        // This resolves low-frequency and ill-conditioned detail much faster than Richardson.
        // Persist only when the forward residual satisfies the user tolerance.
        let n=st.len();
        let apply=|x:&[f64]| ->Vec<f64>{st.iter().map(|r|r.iter().map(|&(i,w)|x[i]*w).sum()).collect()};
        let transpose=|x:&[f64]| ->Vec<f64>{let mut out=vec![0.;n];for(i,r)in st.iter().enumerate(){for &(j,w)in r{out[j]+=x[i]*w;}}out};
        let dot=|a:&[f64],b:&[f64]|a.iter().zip(b).map(|(x,y)|x*y).sum::<f64>();
        for axis in 0..3{
            let mut x:Vec<_>=control.vertices.iter().map(|v|v[axis]).collect();
            let target:Vec<_>=edited.vertices.iter().map(|p|p[axis]).collect();
            let mut r:Vec<_>=target.iter().zip(apply(&x)).map(|(&a,b)|a-b).collect();
            let mut z=transpose(&r);let mut p=z.clone();let mut rho=dot(&z,&z);
            for _ in 0..(2*n).clamp(64,384){
                if r.iter().all(|v|v.abs()<=tolerance){break}
                let q=apply(&p);let den=dot(&q,&q);
                if den<=f64::MIN_POSITIVE||!den.is_finite()||!rho.is_finite(){break}
                let a=rho/den;for i in 0..n{x[i]+=a*p[i];r[i]-=a*q[i];}
                z=transpose(&r);let beta=dot(&z,&z);if rho<=0.||!beta.is_finite(){break}
                for i in 0..n{p[i]=z[i]+beta/rho*p[i];}rho=beta;
            }
            if target.iter().zip(apply(&x)).any(|(&t,v)|!v.is_finite()||(t-v).abs()>tolerance){return Err("surface fit did not reach tolerance".into())}
            for (p,v)in control.vertices.iter_mut().zip(x){p[axis]=v;}
        }
        self.replace_control_level(level,&control)
    }

    /// Explicit Displacement Eraser factors on the displayed multires level.
    /// The reference is the zero-detail limit of the original base.
    pub fn erase_surface_detail(&mut self,level:usize,factors:&[f64],bstrength:f64,tolerance:f64)->Result<(),String>{
        if level==0 || level>self.details.len()||!bstrength.is_finite()||bstrength<0.{return Err("invalid displacement eraser level or strength".into())}
        let mut edited=self.evaluate_surface(level)?;
        if factors.len()!=edited.vertices.len()||factors.iter().any(|w|!w.is_finite()||*w<0.||*w>1.){return Err("invalid displacement eraser factors".into())}
        let mut clean=MultiresControl::new(self.base.clone())?;for _ in 0..level{clean.add_level()?}
        let rest=clean.evaluate_surface(level)?;
        if !same_topology(&edited,&rest){return Err("invalid displacement eraser topology".into())}
        for ((p,q),&w)in edited.vertices.iter_mut().zip(rest.vertices).zip(factors){
            let t=w*bstrength.min(1.);for k in 0..3{p[k]+=(q[k]-p[k])*t;}
        }
        self.replace_surface_level(level,&edited,tolerance)
    }

    pub fn base(&self)->&Mesh{&self.base}
}
#[derive(Clone,Debug)]pub struct StackEntry{pub name:String,pub enabled:bool,pub spec:ModifierSpec}
#[derive(Clone,Debug)]pub struct StackStage{pub name:String,pub input_vertices:usize,pub output_vertices:usize,pub input_faces:usize,pub output_faces:usize,pub source_identity_preserved:bool,pub note:String}
/// Sequential stack with explicit disabled stages, checked finite indices, and per-stage
/// topology break detection (that break invalidates direct cage-index interpretation).
pub fn evaluate_stack_checked(mesh:&Mesh,entries:&[StackEntry])->Result<(Mesh,Vec<StackStage>),String>{
    validate(mesh)?;if entries.len()>128{return Err("modifier stack budget".into())}
    let mut current=mesh.clone();let mut identity=true;let mut steps=vec![];
    for e in entries{if !e.enabled{steps.push(StackStage{name:e.name.clone(),input_vertices:current.vertices.len(),output_vertices:current.vertices.len(),input_faces:current.faces.len(),output_faces:current.faces.len(),source_identity_preserved:identity,note:"disabled".into()});continue}
        let(out,note)=e.spec.evaluate(&current);validate(&out)?;
        identity=identity&&same_topology(&current,&out);
        steps.push(StackStage{name:e.name.clone(),input_vertices:current.vertices.len(),output_vertices:out.vertices.len(),input_faces:current.faces.len(),output_faces:out.faces.len(),source_identity_preserved:identity,note});current=out;
    }Ok((current,steps))
}

type LimitRow=Vec<(usize,f64)>;
fn apply_limit(st:&[LimitRow],p:&[[f64;3]])->Vec<[f64;3]>{st.iter().map(|r|std::array::from_fn(|k|r.iter().map(|&(i,w)|p[i][k]*w).sum())).collect()}
fn limit_stencils(mesh:&Mesh)->Result<Vec<LimitRow>,String>{
    let n=mesh.vertices.len();let mut fans=vec![vec![];n];let mut edge=BTreeMap::<[u32;2],usize>::new();let mut adj=vec![std::collections::BTreeSet::<u32>::new();n];
    for (fi,f)in mesh.faces.iter().enumerate(){if f.vertices.len()!=4{return Err("limit stencil requires quads".into())}
        for j in 0..4{let(a,b)=(f.vertices[j],f.vertices[(j+1)%4]);fans[a as usize].push((fi,j));*edge.entry(canon_edge(a,b)).or_default()+=1;adj[a as usize].insert(b);adj[b as usize].insert(a);}}
    let mut bounds=vec![vec![];n];for([a,b],count)in edge{if count>2{return Err("nonmanifold limit stencil".into())}if count==1{bounds[a as usize].push(b as usize);bounds[b as usize].push(a as usize);}}
    let mut rows=vec![];
    for i in 0..n{let len=adj[i].len();let mut r=vec![];
        if !bounds[i].is_empty(){if bounds[i].len()==2 && len>=3{r.push((i,4./6.));r.extend(bounds[i].iter().map(|&j|(j,1./6.)));}else{r.push((i,1.));}}
        else if len>=3 && len==fans[i].len(){let n=len as f64;let d=n*(n+5.);
            r.push((i,n*n/d));r.extend(adj[i].iter().map(|&j|(j as usize,4./d)));r.extend(fans[i].iter().map(|&(j,k)|(mesh.faces[j].vertices[(k+2)%4]as usize,1./d)));
        }else{r.push((i,1.));}
        rows.push(r)
    }
    Ok(rows)
}
