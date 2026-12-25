//! Column-vector joint evaluation; USD matrices are transposed only at serialization.
#![forbid(unsafe_code)]
#[path="blender_normals.rs"]
pub mod blender_normals;
use aether_core::AetherError;
use aether_geometry::Mesh;
use aether_rigging::{Armature,SkinWeights};
use std::fmt::Write as _;
use super::{JointFrame,write_usda_rig,sanitize_usd_ident};
pub type Matrix = [[f64;4];4];
fn bad()->AetherError {AetherError::InvalidInput("Invalid joint, transform, skin or animation sample".into())}
#[derive(Clone,Copy,Debug)]
pub struct JointTrs {
    pub translation:[f64;3],
    /// Unit quaternion, scalar first.
    pub rotation:[f64;4],
    pub scale:[f64;3],
}
impl JointTrs {
    pub fn matrix(self)->Result<Matrix,AetherError> {
        let q=self.rotation;
        if self.translation.iter().chain(&q).chain(&self.scale).any(|x|!x.is_finite())
            || (q.iter().map(|x|x*x).sum::<f64>()-1.).abs()>1e-6 {return Err(bad());}
        let [w,x,y,z]=q;
        let r=[[1.-2.*(y*y+z*z),2.*(x*y-w*z),2.*(x*z+w*y)],
            [2.*(x*y+w*z),1.-2.*(x*x+z*z),2.*(y*z-w*x)],
            [2.*(x*z-w*y),2.*(y*z+w*x),1.-2.*(x*x+y*y)]];
        Ok(std::array::from_fn(|i|std::array::from_fn(|j| if i==3 {if j==3{1.}else{0.}}else if j==3 {self.translation[i]}else{r[i][j]*self.scale[j]})))
    }
}
pub fn mul(a:Matrix,b:Matrix)->Matrix{
    std::array::from_fn(|i|std::array::from_fn(|j|(0..4).map(|k|a[i][k]*b[k][j]).sum()))
}
fn inverse_affine(m:Matrix)->Result<Matrix,AetherError> {
    let a=m[0];let b=m[1];let c=m[2];
    let cof=[[b[1]*c[2]-b[2]*c[1],a[2]*c[1]-a[1]*c[2],a[1]*b[2]-a[2]*b[1]],
             [b[2]*c[0]-b[0]*c[2],a[0]*c[2]-a[2]*c[0],a[2]*b[0]-a[0]*b[2]],
             [b[0]*c[1]-b[1]*c[0],a[1]*c[0]-a[0]*c[1],a[0]*b[1]-a[1]*b[0]]];
    let d=(0..3).map(|k|a[k]*cof[k][0]).sum::<f64>();
    if !d.is_finite() || d==0.{return Err(bad());}
    let mut r=[[0.;4];4];r[3][3]=1.;
    for i in 0..3 {for j in 0..3 {r[i][j]=cof[i][j]/d;}r[i][3]=-(0..3).map(|k|r[i][k]*m[k][3]).sum::<f64>();}
    Ok(r)
}
pub(super) fn usd_matrix(m:Matrix)->String {
    format!("({})",(0..4).map(|j|format!("({},{},{},{})",m[0][j],m[1][j],m[2][j],m[3][j])).collect::<Vec<_>>().join(","))
}
pub fn world_matrices(arm:&Armature,local:&[Matrix])->Result<Vec<Matrix>,AetherError>{
    if local.len()!=arm.bones.len() || local.iter().flatten().flatten().any(|v|!v.is_finite()){return Err(bad());}
    let mut world=Vec::with_capacity(local.len());
    for (i,(b,m)) in arm.bones.iter().zip(local).enumerate() {
        if arm.bone_index(&b.name)!=Some(i){return Err(bad());}
        world.push(if let Some(p)=&b.parent {mul(world[arm.bone_index(p).filter(|&j|j<i).ok_or_else(bad)?],*m)}else{*m});
    }
    Ok(world)
}
#[derive(Clone,Debug)]
pub struct RigFrame {pub frame:i32,pub joints:Vec<JointTrs>,pub blend_weights:Vec<f32>}
pub struct RigSamples {pub rest:Vec<JointTrs>,pub frames:Vec<RigFrame>}
impl RigSamples {
    pub(super) fn channels(&self,mesh:&Mesh,n:usize)->Result<String,AetherError>{
        let mut scales=vec![];let mut blends=vec![];
        for k in &self.frames{
            if k.joints.len()!=n || k.blend_weights.len()!=mesh.shape_keys.len() ||
                k.blend_weights.iter().any(|v|!v.is_finite()) {return Err(bad());}
            let mut rows=vec![];
            for t in &k.joints {t.matrix()?;if t.scale.iter().any(|s|s.abs()>65504.){return Err(bad());}
                let [x,y,z]=t.scale;rows.push(format!("({x},{y},{z})"));}
            scales.push(format!("{}: [{}]",k.frame,rows.join(",")));
            blends.push(format!("{}: {:?}",k.frame,k.blend_weights));
        }
        let mut s=format!("half3[] scales.timeSamples = {{ {} }}",scales.join(","));
        if !mesh.shape_keys.is_empty(){let names:Vec<_>=mesh.shape_keys.iter().map(|k|sanitize_usd_ident(&k.name)).collect();
          write!(s,"\n   uniform token[] blendShapes = {names:?}\n   float[] blendShapeWeights.timeSamples = {{ {} }}",blends.join(",")).unwrap();}
        Ok(s)
    }
}
/// Merge repeated indices and normalize in f64 before serializing vertex group weights.
pub fn normalized_skin(skin:&SkinWeights,n:usize,vertices:usize)->Result<SkinWeights,AetherError>{
    if skin.vertex_influences.len()!=vertices || n==0 {return Err(bad());}
    let mut rows=Vec::with_capacity(vertices);
    for row in &skin.vertex_influences {
        let mut map=std::collections::BTreeMap::<usize,f64>::new();
        for &(i,w) in row {if i>=n||!w.is_finite()||w<0.{return Err(bad());}
            if w>0.{*map.entry(i).or_default()+=f64::from(w);}}
        let sum: f64=map.values().sum();if !sum.is_finite()||sum<=0.{return Err(bad());}
        rows.push(map.into_iter().map(|(i,w)|(i,(w/sum) as f32)).collect());
    }
    Ok(SkinWeights{vertex_influences:rows})
}
/// Export oriented parent-local rest and animated TRS plus relative (basis) morphs.
pub fn export_rig(mesh:&Mesh,arm:&Armature,skin:&SkinWeights,samples:&RigSamples)->Result<String,AetherError>{
    if samples.rest.len()!=arm.bones.len(){return Err(bad());}
    for t in &samples.rest {inverse_affine(t.matrix()?)?;}
    let tr=samples.frames.iter().map(|f|JointFrame{frame:f.frame,
        translations:f.joints.iter().map(|t|t.translation.map(|v|v as f32)).collect(),
        rotations:f.joints.iter().map(|t|t.rotation.map(|v|v as f32)).collect()}).collect::<Vec<_>>();
    let norm=normalized_skin(skin,arm.bones.len(),mesh.vertices.len())?;
    write_usda_rig(mesh,arm,&norm,&tr,Some(samples))
}
/// Basis-relative morphs precede classic linear blend skinning. Coordinates in skeleton space;
/// geomBindTransform = identity. The evaluator accepts finite positive unnormalized skin weights.
pub fn evaluate(mesh:&Mesh,arm:&Armature,skin:&SkinWeights,rest:&[JointTrs],frame:&RigFrame)->Result<(Vec<Matrix>,Vec<[f64;3]>),AetherError>{
    let mats=|t:&[JointTrs]|->Result<Vec<Matrix>,AetherError>{world_matrices(arm,&t.iter().map(|s|s.matrix()).collect::<Result<Vec<_>,_>>()?)};
    let bind=mats(rest)?;let world=mats(&frame.joints)?;
    let delta=bind.iter().zip(&world).map(|(r,p)|Ok(mul(*p,inverse_affine(*r)?))).collect::<Result<Vec<_>,AetherError>>()?;
    if mesh.vertices.len()!=skin.vertex_influences.len() || mesh.shape_keys.len()!=frame.blend_weights.len()
       || frame.blend_weights.iter().any(|x|!x.is_finite()) || mesh.shape_keys.iter().any(|k|k.offsets.len()!=mesh.vertices.len()){return Err(bad());}
    let mut out=Vec::with_capacity(mesh.vertices.len());
    for (i,(p,weights)) in mesh.vertices.iter().zip(&skin.vertex_influences).enumerate(){
        let mut v=*p;
        for (k,&w) in mesh.shape_keys.iter().zip(&frame.blend_weights){for j in 0..3{v[j]+=f64::from(w)*k.offsets[i][j];}}
        let mut acc=[0.;3];let mut sum=0.;
        for &(idx,w) in weights {if !w.is_finite()||w<0.{return Err(bad());}
          let m=delta.get(idx).ok_or_else(bad)?;let w=f64::from(w);sum+=w;
          for j in 0..3{acc[j]+=w*(m[j][3]+(0..3).map(|k|m[j][k]*v[k]).sum::<f64>());}
        }
        if sum<=0.||acc.iter().any(|v|!v.is_finite()){return Err(bad());}
        out.push(acc.map(|x|x/sum));
    }
    Ok((world,out))
}

/// Write named vertex colours and face-varying primvars. USD stores a UV per polygon loop, not per point.
pub(super) fn write_attributes(out:&mut String,mesh:&Mesh)->Result<(),AetherError>{
    let mut names=std::collections::BTreeSet::new();
    for u in &mesh.uv_layers{let name=sanitize_usd_ident(&u.name);
        if !names.insert(name.clone()) || u.face_corner_uvs.len()!=mesh.faces.len() || u.face_corner_uvs.iter().zip(&mesh.faces).any(|(r,f)|r.len()!=f.vertices.len()||r.iter().flatten().any(|x|!x.is_finite())) {return Err(bad());}
        let data=u.face_corner_uvs.iter().flatten().map(|[a,b]| format!("({a},{b})")).collect::<Vec<_>>().join(",");
        writeln!(out,r#"texCoord2f[] primvars:{name} = [{data}] (interpolation = "faceVarying")"#).unwrap();
    }
    for (name,c) in &mesh.vertex_colors{let name=sanitize_usd_ident(name);
        if !names.insert(name.clone()) || c.len()!=mesh.vertices.len() || c.iter().flatten().any(|x|!x.is_finite()){return Err(bad());}
        let data=c.iter().map(|[r,g,b,a]|format!("({r},{g},{b},{a})")).collect::<Vec<_>>().join(",");
        writeln!(out,r#"color4f[] primvars:{name} = [{data}] (interpolation = "vertex")"#).unwrap();
    }
    if let Some(a)=mesh.custom_attributes.iter().find(|a|a.name=="fbx_corner_normals"&&a.domain=="CORNER") {
        let aether_geometry::AttributeValues::Vec3(ns)=&a.values else{return Err(bad());};
        if ns.len()!=mesh.faces.iter().map(|f|f.vertices.len()).sum::<usize>() || ns.iter().any(|n|n.iter().any(|v|!v.is_finite())||(n.iter().map(|x|x*x).sum::<f32>()-1.).abs()>1e-4){return Err(bad());}
        let data=ns.iter().map(|[x,y,z]|format!("({x},{y},{z})")).collect::<Vec<_>>().join(",");
        writeln!(out,r#"normal3f[] normals = [{data}] (interpolation = "faceVarying")"#).unwrap();
    }
    Ok(())
}
