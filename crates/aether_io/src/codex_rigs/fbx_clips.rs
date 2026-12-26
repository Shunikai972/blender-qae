//! FBX animation channels retain stack/layer identity and integer ticks, including morph curves.
#![forbid(unsafe_code)]
use super::{AetherError,Node,Val,parse_node,find_child};
use std::collections::BTreeMap;
pub const TICKS_PER_SECOND:i64=46_186_158_000;
/// Authored FBX `AnimationLayer` composition metadata matching pinned `ufbx.c`.
#[derive(Clone,Copy,Debug)]
pub struct LayerMeta{
    /// Normalized weight in `[0, 1]` (FBX stores percent in `[0, 100]`).
    pub weight:f64,
    pub mute:bool,
    pub solo:bool,
    /// `0` = Additive, `1` = Override, `2` = OverridePassthrough.
    pub blend_mode:i32,
    /// `0` = ByLayer (quaternion/matrix), `1` = ByChannel (Euler component).
    pub rotation_accumulation:i32,
    /// `0` = Multiply (power blend), `1` = Additive (linear component).
    pub scale_accumulation:i32,
}
impl Default for LayerMeta{
    fn default()->Self{Self{weight:1.,mute:false,solo:false,blend_mode:0,rotation_accumulation:0,scale_accumulation:0}}
}
pub struct Curve {pub target_id:i64,pub target:String,pub property:String,pub component:String,pub key_times:Vec<i64>,pub values:Vec<f64>,pub flags:Vec<i32>}
pub struct Layer {pub name:String,pub meta:LayerMeta,pub curves:Vec<Curve>}
pub struct Clip {pub name:String,pub layer_order:Vec<i64>,pub layers:BTreeMap<i64,Layer>}
#[path="fbx_tangents.rs"]
mod tangents;
pub use tangents::{DetailedCurve,SourceTangent};
pub struct DetailedLayer{pub name:String,pub meta:LayerMeta,pub curves:Vec<DetailedCurve>}
pub struct DetailedClip{pub name:String,pub layer_order:Vec<i64>,pub layers:BTreeMap<i64,DetailedLayer>}
fn parse_layer_meta(n:&Node)->LayerMeta{
    let mut m=LayerMeta::default();
    let Some(p70)=find_child(n,"Properties70") else{return m};
    for p in p70.children.iter().filter(|c|c.name=="P"){
        let Some(k)=p.props.first().and_then(Val::as_str) else{continue};
        let Some(v)=p.props.get(4).and_then(Val::as_f64).filter(|x|x.is_finite()) else{continue};
        match k{
            "Weight"=>{let mut w=v/100.;if w<0.{w=0.;}if w>0.99999{w=1.;}m.weight=w;}
            "Mute"=>m.mute=v!=0.,
            "Solo"=>m.solo=v!=0.,
            "BlendMode"=>m.blend_mode=v as i32,
            "RotationAccumulationMode"=>m.rotation_accumulation=v as i32,
            "ScaleAccumulationMode"=>m.scale_accumulation=v as i32,
            _=>{}
        }
    }
    m
}
fn bad(t:&str)->AetherError {AetherError::ParseError(t.into())}
impl Curve {
    /// Clamp endpoints and evaluate stored constant, constant-next or linear intervals.
    /// Cubic tangents/weighted interpolation are not silently replaced by linear.
    pub fn sample(&self,ticks:i64)->Result<f64,AetherError>{
        if self.key_times.len()!=self.values.len() || self.flags.len()!=self.values.len() || self.values.is_empty(){return Err(bad("Invalid FBX animation lengths"));}
        let j=self.key_times.partition_point(|&t|t<=ticks);
        if j==0{return Ok(self.values[0]);}let i=j-1;
        if j==self.values.len()||self.key_times[i]==ticks{return Ok(self.values[i]);}
        match self.flags[i]&0xe {
            2=> Ok(self.values[if self.flags[i]&0x100!=0{j}else{i}]),
            4=> {let d=i128::from(self.key_times[j])-i128::from(self.key_times[i]);if d<=0{return Err(bad("Unordered FBX keys"));}
                let f=(i128::from(ticks)-i128::from(self.key_times[i])) as f64/d as f64;
                Ok(self.values[i]+f*(self.values[j]-self.values[i]))},
            _=>Err(bad("Unsupported FBX curve interpolation"))
        }
    }
}
fn array<'a>(n:&'a Node,s:&str)->Option<&'a Val>{find_child(n,s)?.props.first()}
/// Historical ABI: preserve curve metadata and explicit constant/linear sampler.
pub fn read(bytes:&[u8])->Result<BTreeMap<i64,Clip>,AetherError>{
    Ok(read_detailed(bytes)?.into_iter().map(|(id,c)|(id,Clip{name:c.name,layer_order:c.layer_order,layers:c.layers.into_iter().map(|(i,l)|(i,Layer{name:l.name,meta:l.meta,curves:l.curves.into_iter().map(|c|c.curve).collect()})).collect()})).collect())
}
/// Rich source reader including run-length encoded attribute floats for source cubic sampling.
pub fn read_detailed(bytes:&[u8])->Result<BTreeMap<i64,DetailedClip>,AetherError>{
    if bytes.get(..23)!=Some(b"Kaydara FBX Binary  \x00\x1a\x00"){return Err(bad("FBX magic"));}
    let v=u32::from_le_bytes(bytes.get(23..27).ok_or_else(||bad("FBX version"))?.try_into().unwrap());
    if !matches!(v,7400|7500){return Err(bad("Unsupported FBX version"));}
    let mut pos=27;let mut nodes=BTreeMap::new();let mut conns=BTreeMap::<i64,Vec<(i64,String)>>::new();
    loop {
        let n=match parse_node(bytes,&mut pos,v>=7500){Some(Some(n))=>n,Some(None)=>break,None=>return Err(bad("Invalid FBX node"))};
        match n.name.as_str(){
            "Objects"=>for o in n.children{if let Some(id)=o.props.first().and_then(Val::as_i64){if nodes.insert(id,o).is_some(){return Err(bad("Duplicate FBX ID"));}}},
            "Connections"=>for c in n.children{if matches!(c.props.first().and_then(Val::as_str),Some("OO"|"OP")){
                if let(Some(i),Some(j))=(c.props.get(1).and_then(Val::as_i64),c.props.get(2).and_then(Val::as_i64)){
                    conns.entry(i).or_default().push((j,c.props.get(3).and_then(Val::as_str).unwrap_or("").into()));
                }
            }},_=>{}
        }
    }
    let links=|id:i64|conns.get(&id).map(Vec::as_slice).unwrap_or(&[]);
    let name=|n:&Node|n.props.get(1).and_then(Val::as_str).unwrap_or("").to_owned();
    let mut out:BTreeMap<_,_>=nodes.iter().filter(|(_,n)|n.name=="AnimationStack").map(|(&id,n)|(id,DetailedClip{name:name(n),layer_order:vec![],layers:BTreeMap::new()})).collect();
    // Preserve authored layer connection order (FBX `Connections` order defines stack evaluation order).
    let mut pos2=27;
    while let Some(Some(n))=parse_node(bytes,&mut pos2,v>=7500){
        if n.name=="Connections"{
            for c in n.children{
                if matches!(c.props.first().and_then(Val::as_str),Some("OO"|"OP")){
                    if let(Some(child),Some(parent))=(c.props.get(1).and_then(Val::as_i64),c.props.get(2).and_then(Val::as_i64)){
                        if let Some(node)=nodes.get(&child){
                            if node.name=="AnimationLayer"{
                                if let Some(clip)=out.get_mut(&parent){
                                    if !clip.layers.contains_key(&child){
                                        clip.layer_order.push(child);
                                        clip.layers.insert(child,DetailedLayer{name:name(node),meta:parse_layer_meta(node),curves:vec![]});
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    for (&cid,c) in &nodes{if c.name!="AnimationCurve"{continue;}
        let Some(Val::I64Arr(times))=array(c,"KeyTime") else{return Err(bad("Missing curve times"));};
        let values:Vec<f64>=match array(c,"KeyValueFloat"){Some(Val::F32Arr(x))=>x.iter().map(|&v|v as f64).collect(),Some(Val::F64Arr(x))=>x.clone(),_=>return Err(bad("Missing curve values"))};
        if times.len()!=values.len()||times.is_empty()||times.windows(2).any(|p|p[0]>=p[1])||values.iter().any(|x|!x.is_finite()){return Err(bad("Invalid animation data"));}
        let mut flags=Vec::with_capacity(times.len());
        match (array(c,"KeyAttrFlags"),array(c,"KeyAttrRefCount")){
            (Some(Val::I32Arr(f)),Some(Val::I32Arr(cnt))) if cnt.len()==f.len()=>for (&bits,&count) in f.iter().zip(cnt){
                if count<=0 || count as usize>times.len()-flags.len(){return Err(bad("Invalid curve flag count"));}
                flags.resize(flags.len()+count as usize,bits);
            },
            (Some(Val::I32Arr(f)),None) if f.len()==times.len()=>flags.extend(f),
            // Unknown interpolation: direct authored keys can still be sampled.
            (None,None)=>flags.resize(times.len(),0),
            _=>return Err(bad("Invalid curve flags"))
        }
        if flags.len()!=times.len(){return Err(bad("Curve flag coverage mismatch"));}
        let attributes=match array(c,"KeyAttrDataFloat"){
            None=>None,
            Some(Val::F32Arr(xs))=>{
                if xs.len()%4!=0{return Err(bad("Invalid tangent array"));}
                let rows=xs.chunks_exact(4).map(|p|<[f32;4]>::try_from(p).unwrap()).collect::<Vec<_>>();
                let mut out=Vec::with_capacity(times.len());
                if let Some(Val::I32Arr(counts))=array(c,"KeyAttrRefCount"){
                    if rows.len()!=counts.len(){return Err(bad("Tangent row count mismatch"));}
                    for (&c,&row) in counts.iter().zip(&rows){
                        if c<=0||c as usize>times.len()-out.len(){return Err(bad("Tangent run length mismatch"));}
                        out.resize(out.len()+c as usize,row);
                    }
                }else{out=rows;}
                if out.len()!=times.len(){return Err(bad("Tangent coverage mismatch"));}
                Some(out)
            }
            _=>return Err(bad("Invalid tangent payload")),
        };
        for (nid,component) in links(cid){if nodes.get(nid).map(|n|n.name.as_str())!=Some("AnimationCurveNode"){continue;}
            for (target,property) in links(*nid).iter().filter(|(_,p)|!p.is_empty()){
                let Some(t)=nodes.get(target) else{continue};
                for (layer,_) in links(*nid).iter().filter(|(_,p)|p.is_empty()){
                    for (stack,_) in links(*layer){if let Some(l)=out.get_mut(stack).and_then(|s|s.layers.get_mut(layer)){
                        l.curves.push(DetailedCurve{curve:Curve{target_id:*target,target:name(t),component:component.clone(),property:property.clone(),key_times:times.clone(),values:values.clone(),flags:flags.clone()},attributes:attributes.clone()});
                    }}
                }
            }
        }
    }
    Ok(out)
}
