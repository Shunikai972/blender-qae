//! Evaluate classic FBX cluster skinning and single-target relative blend channels from actual geometry links.
#![forbid(unsafe_code)]
use super::{AetherError,Node,Val,find_child,parse_node,models::{Transforms,Matrix},clips::Layer,mat4_mul};
use std::collections::{BTreeMap,BTreeSet};
fn bad(s:&str)->AetherError{AetherError::ParseError(s.into())}
fn first<'a>(n:&'a Node,s:&str)->Option<&'a Val>{find_child(n,s)?.props.first()}
fn indexes(n:&Node)->Result<Vec<usize>,AetherError>{match first(n,"Indexes"){Some(Val::I32Arr(x))=>x.iter().map(|&i|usize::try_from(i).map_err(|_|bad("Negative FBX vertex index"))).collect(),None=>Ok(vec![]),_=>Err(bad("Invalid FBX indexes"))}}
fn array(n:&Node,key:&str)->Result<Vec<f64>,AetherError>{let v:Vec<_>=match first(n,key){Some(Val::F64Arr(x))=>x.clone(),Some(Val::F32Arr(x))=>x.iter().map(|v|*v as f64).collect(),_=>return Err(bad(key))};
    if v.iter().any(|v|!v.is_finite()){return Err(bad(key));}Ok(v)}
fn coords(n:&Node)->Result<Vec<[f64;3]>,AetherError>{let v=array(n,"Vertices")?;if v.len()%3!=0{return Err(bad("Bad FBX vertex triplets"));}Ok(v.chunks_exact(3).map(|p|p.try_into().unwrap()).collect())}
pub struct Cluster {pub bone_id:i64,pub indexes:Vec<usize>,pub weights:Vec<f64>,pub mesh_to_bone:Matrix,pub bind_world:Matrix}
pub struct Morph {pub channel_id:i64,pub indexes:Vec<usize>,pub deltas:Vec<[f64;3]>,pub default_percent:f64}
pub struct RigMesh {pub geometry_id:i64,pub model_id:i64,pub positions:Vec<[f64;3]>,pub clusters:Vec<Cluster>,pub morphs:Vec<Morph>}
fn affine(n:&Node,field:&str)->Result<Matrix,AetherError>{let a=array(n,field)?;if a.len()!=16{return Err(bad("Bad cluster matrix length"));}Ok(std::array::from_fn(|i|std::array::from_fn(|j|a[j*4+i])))}
pub fn read(bytes:&[u8])->Result<Vec<RigMesh>,AetherError>{
    if bytes.get(..23)!=Some(b"Kaydara FBX Binary  \x00\x1a\x00"){return Err(bad("FBX magic"));}
    let v=u32::from_le_bytes(bytes.get(23..27).ok_or_else(||bad("FBX version"))?.try_into().unwrap());
    if !matches!(v,7400|7500){return Err(bad("FBX version"));}
    let mut objects=BTreeMap::new();let mut ins=BTreeMap::<i64,Vec<i64>>::new();let mut outs=BTreeMap::<i64,Vec<i64>>::new();let mut pos=27;
    loop{let r=match parse_node(bytes,&mut pos,v>=7500){Some(Some(x))=>x,Some(None)=>break,None=>return Err(bad("Invalid FBX node"))};
        match r.name.as_str(){
            "Objects"=>for n in r.children{if let Some(id)=n.props.first().and_then(Val::as_i64){if objects.insert(id,n).is_some(){return Err(bad("Duplicate FBX object ID"));}}},
            "Connections"=>for c in r.children{if c.props.first().and_then(Val::as_str)==Some("OO"){if let(Some(a),Some(b))=(c.props.get(1).and_then(Val::as_i64),c.props.get(2).and_then(Val::as_i64)){
                ins.entry(b).or_default().push(a);outs.entry(a).or_default().push(b);
            }}},_=>{}
        }
    }
    let kind=|n:&Node|n.props.get(2).and_then(Val::as_str).unwrap_or("").to_string();
    let mut result=vec![];
    for (&id,n) in &objects{
        if n.name!="Geometry"||kind(n)!="Mesh"{continue;}
        let positions=coords(n)?;let mut clusters=vec![];let mut morphs=vec![];let mut skins=0;
        for &deformer in ins.get(&id).into_iter().flatten(){let Some(d)=objects.get(&deformer) else{continue};
            match kind(d).as_str(){
                "Skin"=>{
                    skins+=1;if skins>1{return Err(bad("Multiple skin deformers not supported"));}
                    if let Some(algorithm)=first(d,"SkinningType").and_then(Val::as_str){if !matches!(algorithm,"Linear"|"Rigid"){return Err(bad("Nonlinear FBX skin not supported"));}}
                    for &c in ins.get(&deformer).into_iter().flatten(){let node=objects.get(&c).ok_or_else(||bad("Unresolved cluster source"))?;if kind(node)!="Cluster"{continue;}
                        let ix=indexes(node)?;
                        let w=if ix.is_empty()&&first(node,"Weights").is_none(){vec![]}else{array(node,"Weights")?};
                        if ix.len()!=w.len()||ix.iter().any(|&i|i>=positions.len())||w.iter().any(|&v|v<0.){return Err(bad("Bad cluster membership"));}
                        let bone=ins.get(&c).into_iter().flatten().filter(|i|objects.get(i).map(|o|o.name.as_str())==Some("Model")).copied().collect::<Vec<_>>();
                        if bone.len()!=1{return Err(bad("Ambiguous FBX cluster link"));}
                        clusters.push(Cluster{bone_id:bone[0],indexes:ix,weights:w,mesh_to_bone:affine(node,"Transform")?,bind_world:affine(node,"TransformLink")?});
                    }
                },
                "BlendShape"=>for &channel in ins.get(&deformer).into_iter().flatten(){
                    let node=objects.get(&channel).ok_or_else(||bad("Unresolved shape source"))?;if kind(node)!="BlendShapeChannel"{continue;}
                    let shapes=ins.get(&channel).into_iter().flatten().filter_map(|i|objects.get(i)).filter(|n|kind(n)=="Shape").collect::<Vec<_>>();
                    if shapes.len()!=1{return Err(bad("Multi-target/in-between blendshapes not supported"));}
                    if first(node,"FullWeights").is_some() && array(node,"FullWeights")?!=[100.]{return Err(bad("Nonstandard blend activation not supported"));}
                    let ix=indexes(shapes[0])?;let d=coords(shapes[0])?;
                    if ix.len()!=d.len()||ix.iter().any(|&i|i>=positions.len()){return Err(bad("Invalid shape offsets"));}
                    let pct=first(node,"DeformPercent").and_then(Val::as_f64).unwrap_or(0.);
                    if !pct.is_finite(){return Err(bad("Bad shape weight"));}
                    morphs.push(Morph{channel_id:channel,indexes:ix,deltas:d,default_percent:pct});
                },_=>{}
            }
        }
        let models=outs.get(&id).into_iter().flatten().filter(|i|objects.get(i).map(|o|o.name.as_str())==Some("Model")).collect::<Vec<_>>();
        if models.len()!=1{return Err(bad("Unbound or multiply instanced FBX geometry"));}
        result.push(RigMesh{geometry_id:id,model_id:*models[0],positions,clusters,morphs});
    }Ok(result)
}
impl RigMesh{
    /// Output in source scene world coordinates. Geometric transforms affect the mesh but not child joints.
    pub fn evaluate(&self,nodes:&Transforms,layer:&Layer,tick:i64)->Result<Vec<[f64;3]>,AetherError>{
        let mut p=self.positions.clone();let g=nodes.nodes.get(&self.model_id).ok_or_else(||bad("Missing FBX mesh model"))?.geometry;
        for m in &self.morphs{let mut amount=m.default_percent;let mut seen=false;
            for c in &layer.curves{if c.target_id==m.channel_id&&c.property=="DeformPercent"{if seen{return Err(bad("Ambiguous shape curve"));}seen=true;amount=c.sample(tick)?;}}
            for (&i,d) in m.indexes.iter().zip(&m.deltas){for k in 0..3{p[i][k]+=d[k]*amount*0.01;}}
        }
        let point=|m:Matrix,p:[f64;3]|-> [f64;3]{std::array::from_fn(|i|m[i][3]+(0..3).map(|k|m[i][k]*p[k]).sum::<f64>())};
        let base=nodes.world_at(self.model_id,true,layer,tick)?;
        let mut out=vec![[0.;3];p.len()];let mut sum=vec![0.;p.len()];let mut used=BTreeSet::new();
        for c in &self.clusters{
            if !used.insert(c.bone_id){return Err(bad("Multiple clusters on a single bone not supported"));}
            let world=nodes.world_at(c.bone_id,false,layer,tick)?;let matrix=mat4_mul(world,mat4_mul(c.mesh_to_bone,g));
            for (&i,&w) in c.indexes.iter().zip(&c.weights){let v=point(matrix,p[i]);sum[i]+=w;for j in 0..3{out[i][j]+=w*v[j];}}
        }
        for i in 0..p.len(){out[i]=if sum[i]>0.{out[i].map(|x|x/sum[i])}else{point(base,p[i])};}
        Ok(out)
    }
}
