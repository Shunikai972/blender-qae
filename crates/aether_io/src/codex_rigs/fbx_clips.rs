//! FBX animation channels retain stack/layer identity and integer ticks, including morph curves.
#![forbid(unsafe_code)]
use super::{AetherError,Node,Val,parse_node,find_child};
use std::collections::BTreeMap;
pub const TICKS_PER_SECOND:i64=46_186_158_000;
pub struct Curve {pub target_id:i64,pub target:String,pub property:String,pub component:String,pub key_times:Vec<i64>,pub values:Vec<f64>,pub flags:Vec<i32>}
pub struct Layer {pub name:String,pub curves:Vec<Curve>}
pub struct Clip {pub name:String,pub layers:BTreeMap<i64,Layer>}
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
pub fn read(bytes:&[u8])->Result<BTreeMap<i64,Clip>,AetherError>{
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
    let mut out:BTreeMap<_,_>=nodes.iter().filter(|(_,n)|n.name=="AnimationStack").map(|(&id,n)|(id,Clip{name:name(n),layers:BTreeMap::new()})).collect();
    for (&id,n) in &nodes{if n.name=="AnimationLayer"{for &(parent,_) in links(id){if let Some(c)=out.get_mut(&parent){c.layers.insert(id,Layer{name:name(n),curves:vec![]});}}}}
    for (&cid,c) in &nodes{if c.name!="AnimationCurve"{continue;}
        let Some(Val::I64Arr(times))=array(c,"KeyTime") else{return Err(bad("Missing curve times"));};
        let values:Vec<f64>=match array(c,"KeyValueFloat"){Some(Val::F32Arr(x))=>x.iter().map(|&v|v as f64).collect(),Some(Val::F64Arr(x))=>x.clone(),_=>return Err(bad("Missing curve values"))};
        if times.len()!=values.len()||times.is_empty()||times.windows(2).any(|p|p[0]>=p[1])||values.iter().any(|x|!x.is_finite()){return Err(bad("Invalid animation data"));}
        let mut flags=Vec::with_capacity(times.len());
        match (array(c,"KeyAttrFlags"),array(c,"KeyAttrRefCount")){
            (Some(Val::I32Arr(f)),Some(Val::I32Arr(cnt))) if cnt.len()==f.len()=>for (&bits,&count) in f.iter().zip(cnt){
                if count<0 || count as usize>times.len()-flags.len(){return Err(bad("Invalid curve flag count"));}
                flags.resize(flags.len()+count as usize,bits);
            },
            (Some(Val::I32Arr(f)),None) if f.len()==times.len()=>flags.extend(f),
            // Unknown interpolation: direct authored keys can still be sampled.
            (None,None)=>flags.resize(times.len(),0),
            _=>return Err(bad("Invalid curve flags"))
        }
        if flags.len()!=times.len(){return Err(bad("Curve flag coverage mismatch"));}
        for (nid,component) in links(cid){if nodes.get(nid).map(|n|n.name.as_str())!=Some("AnimationCurveNode"){continue;}
            for (target,property) in links(*nid).iter().filter(|(_,p)|!p.is_empty()){
                let Some(t)=nodes.get(target) else{continue};
                for (layer,_) in links(*nid).iter().filter(|(_,p)|p.is_empty()){
                    for (stack,_) in links(*layer){if let Some(l)=out.get_mut(stack).and_then(|s|s.layers.get_mut(layer)){
                        l.curves.push(Curve{target_id:*target,target:name(t),component:component.clone(),property:property.clone(),key_times:times.clone(),values:values.clone(),flags:flags.clone()});
                    }}
                }
            }
        }
    }
    Ok(out)
}
