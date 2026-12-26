//! Explicit bounded USD authored scalar-default composition. This resolves local layer-stack
//! opinions, selected variant paths, reference list operations and mapped external/internal
//! references. Unsupported arcs/sample/array values remain visible, not manufactured.
#![forbid(unsafe_code)]
use super::{import_usdc_composition,Composition,invalid,count,index};
use crate::usdc::*;
use aether_core::AetherError;
use std::collections::{BTreeMap,BTreeSet};

#[derive(Debug,Clone,PartialEq)]
pub enum ScalarValue {
    Bool(bool),Int(i64),UInt(u64),Real(f64),Text(String),Vector(Vec<f64>),Blocked,Unsupported(u8),
}
#[derive(Debug,Clone,PartialEq)]
pub struct DefaultOpinion{pub type_name:Option<String>,pub value:ScalarValue}
#[derive(Debug,Default)]
pub struct ScalarComposition{
    pub defaults:BTreeMap<String,DefaultOpinion>,
    pub unresolved_assets:Vec<String>,
    pub unsupported_arcs:Vec<String>,
}
#[derive(Clone,Debug,Eq,PartialEq)]
struct ArcKey{asset:String,target:String,offset:u64,scale:u64}
#[derive(Default)]
struct RefOps{flags:u8,entries:Vec<(&'static str,ArcKey)>}
#[derive(Default)]
struct PathOps{flags:u8,entries:Vec<(&'static str,String)>}
struct Layer{
    meta:Composition,
    local:BTreeMap<String,DefaultOpinion>,
    refs:BTreeMap<String,RefOps>,
    payloads:BTreeMap<String,RefOps>,
    inherits:BTreeMap<String,PathOps>,
    specializes:BTreeMap<String,PathOps>,
    inactive:BTreeSet<String>,
    unsupported:Vec<String>,
}

fn scalar(data:&[u8],v:u64,tokens:&[String],strings:&[&String])->Result<ScalarValue,AetherError>{
    let id=((v>>48)&255) as u8;let off=(v&REP_PAYLOAD_MASK) as usize;let inl=v&REP_INLINE_BIT!=0;
    if v&REP_ARRAY_BIT!=0{return Ok(ScalarValue::Unsupported(id));}
    let bytes=|n:usize|data.get(off..off.checked_add(n).ok_or_else(invalid)?).ok_or_else(invalid);
    let half=|b:u16|->f64{
        let e=(b>>10)&31;let f=(b&1023) as f64;
        let x=match e{0=>f*2.0_f64.powi(-24),31 if f==0.=>f64::INFINITY,31=>f64::NAN,_=>(1.+f/1024.)*2.0_f64.powi(i32::from(e)-15)};
        if b&0x8000!=0{-x}else{x}
    };
    Ok(match (id,inl){
        (1,true)=>ScalarValue::Bool(off!=0),
        (2,true)=>ScalarValue::UInt((off&255) as u64),
        (3,true)|(5,true)=>ScalarValue::Int(off as u32 as i32 as i64),
        (4,true)|(6,true)=>ScalarValue::UInt(off as u32 as u64),
        (5,false)=>ScalarValue::Int(i64::from_le_bytes(bytes(8)?.try_into().unwrap())),
        (6,false)=>ScalarValue::UInt(u64::from_le_bytes(bytes(8)?.try_into().unwrap())),
        (7,true)=>ScalarValue::Real(half(off as u16)),
        (7,false)=>ScalarValue::Real(half(u16::from_le_bytes(bytes(2)?.try_into().unwrap()))),
        (8,true)|(9,true)=>ScalarValue::Real(f32::from_bits(off as u32) as f64),
        (8,false)=>ScalarValue::Real(f32::from_le_bytes(bytes(4)?.try_into().unwrap()) as f64),
        (9,false)=>ScalarValue::Real(f64::from_le_bytes(bytes(8)?.try_into().unwrap())),
        (10,true)|(12,true)=>ScalarValue::Text((*strings.get(off).ok_or_else(invalid)?).clone()),
        (11,true)=>ScalarValue::Text(tokens.get(off).ok_or_else(invalid)?.clone()),
        (51,_)=>ScalarValue::Blocked,
        (19..=30,_)=>{
            let n=2+usize::from((id-19)/4);let ty=(id-19)%4;
            if inl{ScalarValue::Vector((0..n).map(|i|((off>>(8*i)) as u8 as i8) as f64).collect())}
            else{
                let sz=match ty{0=>8,1|3=>4,_=>2};
                ScalarValue::Vector(bytes(n*sz)?.chunks_exact(sz).map(|b| match ty{
                    0=>f64::from_le_bytes(b.try_into().unwrap()),1=>f32::from_le_bytes(b.try_into().unwrap()) as f64,
                    2=>half(u16::from_le_bytes(b.try_into().unwrap())),_=>i32::from_le_bytes(b.try_into().unwrap()) as f64}).collect())
            }
        }
        _=>ScalarValue::Unsupported(id),
    })
}
fn parse_path_list(data:&[u8],rep:u64,paths:&[String])->Result<PathOps,AetherError>{
    let mut r=data.get((rep&REP_PAYLOAD_MASK) as usize..).ok_or_else(invalid)?;
    if r.is_empty(){return Err(invalid());}
    let flags=r[0];r=&r[1..];
    if flags&128!=0{return Err(invalid());}
    let mut entries=vec![];
    for (bit,op) in [(2u8,"explicit"),(4,"add"),(32,"prepend"),(64,"append"),(8,"delete"),(16,"order")]{
        if flags&bit==0{continue;}
        for _ in 0..count(&mut r)?{
            let pi=index(&mut r)?;
            let target=paths.get(pi).ok_or_else(invalid)?.clone();
            entries.push((op,target));
        }
    }
    Ok(PathOps{flags,entries})
}
fn parse_layer(data:&[u8])->Result<Layer,AetherError>{
    let meta=import_usdc_composition(data)?;
    let h=parse_usdc_header(data)?;let toks=decode_tokens(data,&h)?;
    let fields=decode_fields(data,&h)?;let sets=decode_fieldsets(data,&h)?;let paths=decode_paths(data,&h,&toks)?;
    let specs=decode_specs(data,&h)?;
    let (_,start,len)=h.sections.iter().find(|s|s.0=="STRINGS").ok_or_else(invalid)?;
    let mut r=data.get(*start as usize..).and_then(|b|b.get(..*len as usize)).ok_or_else(invalid)?;
    let mut strings=vec![];for _ in 0..count(&mut r)?{strings.push(toks.get(index(&mut r)?).ok_or_else(invalid)?);}
    let mut local=BTreeMap::new();let mut refs=BTreeMap::new();let mut payloads=BTreeMap::new();
    let mut inherits=BTreeMap::new();let mut specializes=BTreeMap::new();let mut inactive=BTreeSet::new();let mut unsupported=vec![];
    for (pi,fs,_) in specs{
        let path=paths.get(pi).ok_or_else(invalid)?;
        let mut v=None;let mut ty=None;
        for &idx in sets.get(fs..).ok_or_else(invalid)?.iter().take_while(|i|**i>=0){
            let &(ti,rep)=fields.get(idx as usize).ok_or_else(invalid)?;
            let field=toks.get(ti).ok_or_else(invalid)?;
            match field.as_str(){
                "default" if path.contains('.')=>{v=Some(scalar(data,rep,&toks,&strings)?);}
                "typeName" if path.contains('.')&&rep&REP_INLINE_BIT!=0=>{ty=Some(toks.get((rep&REP_PAYLOAD_MASK) as usize).ok_or_else(invalid)?.clone());}
                "references"=>{
                    let &flags=data.get((rep&REP_PAYLOAD_MASK) as usize).ok_or_else(invalid)?;
                    refs.insert(path.clone(),RefOps{flags,entries:vec![]});
                }
                "payload"|"payloads"=>{
                    let &flags=data.get((rep&REP_PAYLOAD_MASK) as usize).ok_or_else(invalid)?;
                    payloads.insert(path.clone(),RefOps{flags,entries:vec![]});
                }
                "inheritPaths"=>{inherits.insert(path.clone(),parse_path_list(data,rep,&paths)?);}
                "specializes"=>{specializes.insert(path.clone(),parse_path_list(data,rep,&paths)?);}
                "relocates"|"timeSamples"|"clips"=>unsupported.push(format!("{path}:{field}")),
                "active" if matches!(scalar(data,rep,&toks,&strings)?,ScalarValue::Bool(false))=>{
                    inactive.insert(path.clone());
                    unsupported.push(format!("{path}:inactive"));
                }
                _=>{}
            }
        }
        if let Some(value)=v{local.insert(path.clone(),DefaultOpinion{type_name:ty,value});}
    }
    for a in &meta.references{
        let key=ArcKey{asset:a.asset.clone(),target:a.target.clone(),offset:a.offset.to_bits(),scale:a.scale.to_bits()};
        refs.get_mut(&a.owner).ok_or_else(invalid)?.entries.push((a.operation,key));
    }
    for a in &meta.payloads{
        let key=ArcKey{asset:a.asset.clone(),target:a.target.clone(),offset:a.offset.to_bits(),scale:a.scale.to_bits()};
        payloads.get_mut(&a.owner).ok_or_else(invalid)?.entries.push((a.operation,key));
    }
    Ok(Layer{meta,local,refs,payloads,inherits,specializes,inactive,unsupported})
}
type Selections=BTreeMap<(String,String),String>;
fn active_path(path:&str,sel:&Selections)->Option<String>{
    let (prim,prop)=if let Some((a,b))=path.split_once('.') {(a,Some(b))}else{(path,None)};
    let mut active=String::new();
    for part in prim.split('/').filter(|x|!x.is_empty()){
        if let Some(v)=part.strip_prefix('{').and_then(|p|p.strip_suffix('}')){
            let (n,c)=v.split_once('=')?;
            if sel.get(&(active.clone(),n.into())).map(String::as_str)!=Some(c){return None;}
        }else{active.push('/');active.push_str(part);}
    }
    if active.is_empty(){active.push('/');}
    if let Some(p)=prop{active.push('.');active.push_str(p);}
    Some(active)
}
fn under(path:&str,root:&str)->bool{
 root=="/"||path.strip_prefix(root).is_some_and(|s|s.is_empty()||s.starts_with('/')||s.starts_with('.'))
}
fn map_path(path:&str,root:&str,owner:&str)->Option<String>{
 if !under(path,root){return None;}
 let suffix=if root=="/"{path}else{path.strip_prefix(root)?};
 Some(format!("{owner}{suffix}"))
}
struct Engine<'a>{resolver:&'a dyn Fn(&str)->Option<Vec<u8>>,budget:usize,seen:BTreeSet<String>}
fn apply_list(dest:&mut Vec<ArcKey>,ops:&RefOps)->bool{
    if ops.flags&1!=0{
        dest.clear();
        for(_,a)in ops.entries.iter().filter(|(op,_)|*op=="explicit"){if !dest.contains(a){dest.push(a.clone());}}
        return false;
    }
    for(_,a)in ops.entries.iter().filter(|(op,_)|*op=="delete"){dest.retain(|d|d!=a);}
    let mut prefix=vec![];
    for(_,a)in ops.entries.iter().filter(|(op,_)|*op=="prepend"){
        dest.retain(|d|d!=a);if !prefix.contains(a){prefix.push(a.clone());}
    }
    prefix.append(dest);*dest=prefix;
    for(_,a)in ops.entries.iter().filter(|(op,_)|*op=="append"){dest.retain(|d|d!=a);dest.push(a.clone());}
    ops.flags&(4|16)!=0
}
impl Engine<'_>{
    fn collect(&mut self,bytes:&[u8],depth:usize,layers:&mut Vec<Layer>,report:&mut ScalarComposition)->Result<(),AetherError>{
        if self.budget==0{return Err(invalid());}self.budget-=1;
        let l=parse_layer(bytes)?;let sub=l.meta.sub_layers.clone();
        report.unsupported_arcs.extend(l.unsupported.iter().cloned());layers.push(l);
        for id in sub{
            if depth==0||!self.seen.insert(id.clone()){report.unresolved_assets.push(id);continue;}
            if let Some(data)=(self.resolver)(&id){self.collect(&data,depth-1,layers,report)?;}else{report.unresolved_assets.push(id.clone());}
            self.seen.remove(&id);
        }
        Ok(())
    }
    fn compose(&mut self,bytes:&[u8],depth:usize)->Result<(ScalarComposition,Option<String>),AetherError>{
        let mut report=ScalarComposition::default();let mut layers=vec![];self.collect(bytes,depth,&mut layers,&mut report)?;
        let default=layers.first().and_then(|l|l.meta.default_prim.clone());let mut sel=Selections::new();
        for l in &layers{for(k,v)in &l.meta.selections{sel.entry(k.clone()).or_insert_with(||v.clone());}}
        for l in &layers{
            for(k,v)in &l.local{if let Some(p)=active_path(k,&sel){report.defaults.entry(p).or_insert_with(||v.clone());}}
        }
        // List operations apply weak-to-strong; explicit (including empty) resets lower lists.
        let mut arcs=BTreeMap::<String,Vec<ArcKey>>::new();
        for l in layers.iter().rev(){
          for(owner,ops)in &l.refs{
            let Some(p)=active_path(owner,&sel) else{continue};
            let dest=arcs.entry(p.clone()).or_default();
            if apply_list(dest,ops){report.unsupported_arcs.push(format!("{p}:legacyRefAddOrOrder"));}
          }
        }
        let mut owners=arcs.keys().cloned().collect::<Vec<_>>();
        owners.sort_by_key(|s|std::cmp::Reverse(s.matches('/').count()));
        let mut done=BTreeSet::new();let mut active=BTreeSet::new();
        for p in owners{self.apply_owner(&p,&arcs,depth,&mut report,&mut done,&mut active)?;}
        report.unresolved_assets.sort();report.unresolved_assets.dedup();report.unsupported_arcs.sort();report.unsupported_arcs.dedup();
        Ok((report,default))
    }
    fn apply_owner(&mut self,owner:&str,arcs:&BTreeMap<String,Vec<ArcKey>>,depth:usize,report:&mut ScalarComposition,
        done:&mut BTreeSet<String>,active:&mut BTreeSet<String>)->Result<(),AetherError>{
        if done.contains(owner){return Ok(());}
        if active.len()>=64{report.unresolved_assets.push(format!("internal-depth:{owner}"));return Ok(());}
        if !active.insert(owner.into()){report.unresolved_assets.push(format!("cycle:{owner}"));return Ok(());}
        if let Some(links)=arcs.get(owner){
          for a in links{
            if a.asset.is_empty(){
                if a.target.is_empty()||under(owner,&a.target){report.unresolved_assets.push(format!("internal:{owner}:{}",a.target));continue;}
                let deps=arcs.keys().filter(|p|under(p,&a.target)).cloned().collect::<Vec<_>>();
                for d in deps{self.apply_owner(&d,arcs,depth,report,done,active)?;}
                let mapped=report.defaults.iter().filter_map(|(p,v)|map_path(p,&a.target,owner).map(|q|(q,v.clone()))).collect::<Vec<_>>();
                for(k,v)in mapped{report.defaults.entry(k).or_insert(v);}
            }else{
                if depth==0||!self.seen.insert(a.asset.clone()){report.unresolved_assets.push(a.asset.clone());continue;}
                if let Some(data)=(self.resolver)(&a.asset){
                    let (sub,default)=self.compose(&data,depth-1)?;
                    report.unresolved_assets.extend(sub.unresolved_assets);report.unsupported_arcs.extend(sub.unsupported_arcs);
                    let src=if a.target.is_empty(){default.map(|d|format!("/{}",d.trim_start_matches('/')))}else{Some(a.target.clone())};
                    if let Some(src)=src{
                        for(p,v)in sub.defaults{if let Some(q)=map_path(&p,&src,owner){report.defaults.entry(q).or_insert(v);}}
                    }else{report.unresolved_assets.push(a.asset.clone());}
                }else{report.unresolved_assets.push(a.asset.clone());}
                self.seen.remove(&a.asset);
            }
          }
        }
        active.remove(owner);done.insert(owner.into());Ok(())
    }
}
fn apply_path_list(dest:&mut Vec<String>,ops:&PathOps)->bool{
    if ops.flags&1!=0{
        dest.clear();
        for(_,p)in ops.entries.iter().filter(|(op,_)|*op=="explicit"){if !dest.contains(p){dest.push(p.clone());}}
        return false;
    }
    for(_,p)in ops.entries.iter().filter(|(op,_)|*op=="delete"){dest.retain(|d|d!=p);}
    let mut prefix=vec![];
    for(_,p)in ops.entries.iter().filter(|(op,_)|*op=="prepend"){
        dest.retain(|d|d!=p);if !prefix.contains(p){prefix.push(p.clone());}
    }
    prefix.append(dest);*dest=prefix;
    for(_,p)in ops.entries.iter().filter(|(op,_)|*op=="append"){dest.retain(|d|d!=p);dest.push(p.clone());}
    ops.flags&(4|16)!=0
}
/// Bounded scalar/default layer-stack resolver (explicit/prepend/append/delete references).
/// No ambient filesystem, full USD layer composition, payload, time or value resolution claim.
/// Arrays and unsupported ValueRep kinds are kept as Unsupported, arcs are reported separately.
pub fn resolve_scalar_defaults(data:&[u8],resolver:&dyn Fn(&str)->Option<Vec<u8>>,max_depth:usize)->Result<ScalarComposition,AetherError>{
    let mut engine=Engine{resolver,budget:256,seen:BTreeSet::new()};
    Ok(engine.compose(data,max_depth.min(8))?.0)
}

/// LIVRPS scalar-default resolver supporting nested `variantSet` selections, `subLayers`,
/// `inheritPaths`, `references`, optional `payload`/`payloads` (`load_payloads`), `specializes`,
/// and `active = false` prim pruning.
pub fn resolve_livrps_defaults(
    data:&[u8],
    resolver:&dyn Fn(&str)->Option<Vec<u8>>,
    max_depth:usize,
    load_payloads:bool,
)->Result<ScalarComposition,AetherError>{
    fn collect_layers(
        bytes:&[u8],
        resolver:&dyn Fn(&str)->Option<Vec<u8>>,
        depth:usize,
        budget:&mut usize,
        seen:&mut BTreeSet<String>,
        layers:&mut Vec<Layer>,
        unresolved:&mut Vec<String>,
    )->Result<(),AetherError>{
        if *budget==0{return Err(invalid());}*budget-=1;
        let l=parse_layer(bytes)?;let sub=l.meta.sub_layers.clone();
        layers.push(l);
        for id in sub{
            if depth==0||!seen.insert(id.clone()){unresolved.push(id);continue;}
            if let Some(d)=resolver(&id){collect_layers(&d,resolver,depth-1,budget,seen,layers,unresolved)?;}
            else{unresolved.push(id.clone());}
            seen.remove(&id);
        }
        Ok(())
    }
    fn resolve_rec(
        bytes:&[u8],
        resolver:&dyn Fn(&str)->Option<Vec<u8>>,
        depth:usize,
        load_payloads:bool,
        budget:&mut usize,
        seen:&mut BTreeSet<String>,
    )->Result<(ScalarComposition,Option<String>),AetherError>{
        let mut report=ScalarComposition::default();
        let mut layers=vec![];
        collect_layers(bytes,resolver,depth,budget,seen,&mut layers,&mut report.unresolved_assets)?;
        let default_prim=layers.first().and_then(|l|l.meta.default_prim.clone());
        // Iteratively expand nested variant selections (a selection inside an active variant activates child variants).
        let mut sel=Selections::new();
        for l in &layers{for(k,v)in &l.meta.selections{if !k.0.contains('{'){sel.entry(k.clone()).or_insert_with(||v.clone());}}}
        for _ in 0..8{
            let before=sel.len();
            for l in &layers{
                for((p,set),choice)in &l.meta.selections{
                    if let Some(ap)=active_path(p,&sel){
                        sel.entry((ap,set.clone())).or_insert_with(||choice.clone());
                    }
                }
            }
            if sel.len()==before{break;}
        }
        let mut inactive=BTreeSet::new();
        for l in &layers{for p in &l.inactive{if let Some(ap)=active_path(p,&sel){inactive.insert(ap);}}}
        let is_pruned=|p:&str|inactive.iter().any(|dead|under(p,dead));
        // L + V: Local layer stack opinions (strong-to-weak), keeping non-variant opinions stronger than variant opinions.
        let mut local_plain=vec![];
        let mut local_var=vec![];
        for l in &layers{
            for(k,v)in &l.local{
                if let Some(ap)=active_path(k,&sel){
                    if k.contains('{'){local_var.push((ap,v.clone()));}else{local_plain.push((ap,v.clone()));}
                }
            }
        }
        for(p,v)in local_plain{if !is_pruned(&p){report.defaults.entry(p).or_insert(v);}}
        let apply_path_arc=|src_map:&mut BTreeMap<String,Vec<String>>,layers:&[Layer],get:fn(&Layer)->&BTreeMap<String,PathOps>,report:&mut ScalarComposition|{
            for l in layers.iter().rev(){
                for(owner,ops)in get(l){
                    if let Some(p)=active_path(owner,&sel){
                        let dest=src_map.entry(p.clone()).or_default();
                        if apply_path_list(dest,ops){report.unsupported_arcs.push(format!("{p}:legacyPathOp"));}
                    }
                }
            }
        };
        let mut inherit_arcs=BTreeMap::new();
        let mut spec_arcs=BTreeMap::new();
        apply_path_arc(&mut inherit_arcs,&layers,|l|&l.inherits,&mut report);
        apply_path_arc(&mut spec_arcs,&layers,|l|&l.specializes,&mut report);
        // Apply I (inherits) before V (variant opinions) per OpenUSD LIVRPS ordering: L > I > V > R > P > S.
        let snapshot_before_var=report.defaults.clone();
        let copy_internal=|arcs:&BTreeMap<String,Vec<String>>,base:&BTreeMap<String,DefaultOpinion>,dst:&mut BTreeMap<String,DefaultOpinion>|{
            for(owner,targets)in arcs{
                if is_pruned(owner){continue;}
                for target in targets{
                    if under(owner,target){continue;}
                    for(p,v)in base{
                        if let Some(q)=map_path(p,target,owner){
                            if !is_pruned(&q){dst.entry(q).or_insert_with(||v.clone());}
                        }
                    }
                }
            }
        };
        copy_internal(&inherit_arcs,&snapshot_before_var,&mut report.defaults);
        // V: Variant opinions.
        for(p,v)in local_var{if !is_pruned(&p){report.defaults.entry(p).or_insert(v);}}
        // R: References, P: Payloads (when load_payloads).
        let apply_ref_arcs=|get:fn(&Layer)->&BTreeMap<String,RefOps>,report:&mut ScalarComposition,budget:&mut usize,seen:&mut BTreeSet<String>|->Result<(),AetherError>{
            let mut arcs=BTreeMap::<String,Vec<ArcKey>>::new();
            for l in layers.iter().rev(){
                for(owner,ops)in get(l){
                    if let Some(p)=active_path(owner,&sel){
                        let dest=arcs.entry(p.clone()).or_default();
                        if apply_list(dest,ops){report.unsupported_arcs.push(format!("{p}:legacyRefAddOrOrder"));}
                    }
                }
            }
            for(owner,links)in arcs{
                if is_pruned(&owner){continue;}
                for a in links{
                    if a.asset.is_empty(){
                        if a.target.is_empty()||under(&owner,&a.target){continue;}
                        let mapped:Vec<_>=report.defaults.iter().filter_map(|(p,v)|map_path(p,&a.target,&owner).map(|q|(q,v.clone()))).collect();
                        for(k,v)in mapped{if !is_pruned(&k){report.defaults.entry(k).or_insert(v);}}
                    }else{
                        if depth==0||!seen.insert(a.asset.clone()){report.unresolved_assets.push(a.asset.clone());continue;}
                        if let Some(sub_bytes)=resolver(&a.asset){
                            let (sub,def)=resolve_rec(&sub_bytes,resolver,depth-1,load_payloads,budget,seen)?;
                            report.unresolved_assets.extend(sub.unresolved_assets);
                            report.unsupported_arcs.extend(sub.unsupported_arcs);
                            let src=if a.target.is_empty(){def.map(|d|format!("/{}",d.trim_start_matches('/')))}else{Some(a.target.clone())};
                            if let Some(src)=src{
                                for(p,v)in sub.defaults{
                                    if let Some(q)=map_path(&p,&src,&owner){
                                        if !is_pruned(&q){report.defaults.entry(q).or_insert(v);}
                                    }
                                }
                            }else{report.unresolved_assets.push(a.asset.clone());}
                        }else{report.unresolved_assets.push(a.asset.clone());}
                        seen.remove(&a.asset);
                    }
                }
            }
            Ok(())
        };
        apply_ref_arcs(|l|&l.refs,&mut report,budget,seen)?;
        if load_payloads{apply_ref_arcs(|l|&l.payloads,&mut report,budget,seen)?;}
        // S: Specializes (weakest arc in LIVRPS).
        let snap_for_spec=report.defaults.clone();
        copy_internal(&spec_arcs,&snap_for_spec,&mut report.defaults);
        // Remove inactive prims from any arc-inherited opinions as well.
        report.defaults.retain(|p,_|!is_pruned(p));
        report.unresolved_assets.sort();report.unresolved_assets.dedup();
        report.unsupported_arcs.sort();report.unsupported_arcs.dedup();
        Ok((report,default_prim))
    }
    let mut budget=256usize;
    let mut seen=BTreeSet::new();
    Ok(resolve_rec(data,resolver,max_depth.min(8),load_payloads,&mut budget,&mut seen)?.0)
}

#[cfg(test)]
mod tests{
    use super::*;
    fn arc(id:&str)->ArcKey{ArcKey{asset:id.into(),target:"/Asset".into(),offset:0f64.to_bits(),scale:1f64.to_bits()}}
    #[test]
    fn explicit_empty_list_is_a_real_opinion(){
        let mut v=vec![arc("A"),arc("B")];assert!(!apply_list(&mut v,&RefOps{flags:1,entries:vec![]}));
        assert!(v.is_empty());
    }
    #[test]
    fn list_edit_order_and_uniqueness(){
        let mut v=vec![arc("A"),arc("B"),arc("C")];
        let ops=RefOps{flags:8|32|64,entries:vec![("delete",arc("A")),("prepend",arc("C")),("prepend",arc("D")),
            ("prepend",arc("D")),("append",arc("C")),("append",arc("B"))]};
        assert!(!apply_list(&mut v,&ops));assert_eq!(v,vec![arc("D"),arc("C"),arc("B")]);
    }
    #[test]
    fn variant_property_path_and_reference_boundary(){
        let mut s=Selections::new();s.insert(("/Variant".into(),"kind".into()),"blue".into());
        assert_eq!(active_path("/Variant/{kind=blue}.choice",&s).as_deref(),Some("/Variant.choice"));
        assert_eq!(active_path("/Variant/{kind=blue}/Child.x",&s).as_deref(),Some("/Variant/Child.x"));
        assert!(active_path("/Variant/{kind=red}.choice",&s).is_none());
        assert_eq!(map_path("/Asset.color","/Asset","/Object").as_deref(),Some("/Object.color"));
        assert!(map_path("/Assets.color","/Asset","/Object").is_none());
    }
    #[test]
    fn block_and_unknown_values_are_not_data_fabrication(){
        assert_eq!(scalar(&[],51u64<<48,&[],&[]).unwrap(),ScalarValue::Blocked);
        assert_eq!(scalar(&[],(24u64<<48)|REP_ARRAY_BIT,&[],&[]).unwrap(),ScalarValue::Unsupported(24));
    }
}
