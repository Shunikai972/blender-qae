//! Serializable, name-addressed catalog graph with nested node groups and explicit outputs.
//! This is an AETHER interchange contract, not an arbitrary .blend importer.
use crate::{eval_blender_node, zones::state::mesh_cost, CatalogValue as V};
use aether_core::AetherError;
use serde::{Deserialize,Serialize};
use std::collections::{BTreeMap,BTreeSet};

type R<T>=Result<T,AetherError>;
type Values=BTreeMap<String,V>;
fn bad(msg:impl std::fmt::Display)->AetherError{AetherError::InvalidInput(format!("Catalog graph: {msg}"))}
const WORK:usize=16_000_000;
pub const MAX_JSON:usize=8_000_000;

#[derive(Clone,Copy,Debug,Serialize,Deserialize,PartialEq,Eq)]
pub enum Kind { Float, Int, Bool, Text, Vec3, Quat, Matrix4, Color, Geometry, Grid, Instances, Bytes, Bundle, List, Vec2, Vec4, IntVec2, IntVec3, Menu }
impl Kind{
    fn accepts(self,v:&V)->bool{
        matches!((self,v),(Self::Float,V::Float(_))|(Self::Int,V::Int(_))|(Self::Bool,V::Bool(_))|
        (Self::Text,V::Text(_))|(Self::List,V::List{..})|(Self::Vec3,V::Vec3(_))|(Self::Quat,V::Quat(_))|(Self::Matrix4,V::Matrix4(_))|
        (Self::Color,V::Color(_))|(Self::Geometry,V::Geometry(_))|(Self::Grid,V::Grid{..})|(Self::Instances,V::Instances{..})|
        (Self::Bytes,V::Bytes(_))|(Self::Bundle,V::Bundle(_))|(Self::Vec2,V::Vec2(_))|(Self::Vec4,V::Vec4(_))|
        (Self::IntVec2,V::IntVec2(_))|(Self::IntVec3,V::IntVec3(_))|(Self::Menu,V::Menu{..}))
    }
}

/// Dynamic editor item identity is separate from the order displayed to the
/// user. Link sockets keep \`Item_{id}\` through moves/renames/deletions.
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
pub struct SocketItem {
    pub id:i32,pub name:String,pub kind:Kind,
    #[serde(default)]pub socket_type:Option<String>,
    #[serde(default)]pub structure_type:Option<String>,
    #[serde(default)]pub domain:Option<String>,
    /// Stable explicit identifiers for each socket side (input/output, paired
    /// zone sockets, etc.). A field/grid item can have different prefixes.
    #[serde(default)]pub socket_identifiers:BTreeMap<String,String>,
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
pub struct SocketItemCollection {
    #[serde(default="default_socket_prefix")]pub prefix:String,
    pub items:Vec<SocketItem>,
    pub next_identifier:i32,
    pub active:Option<i32>,
}
fn default_socket_prefix()->String{"Item_".into()}
impl Default for SocketItemCollection{
    fn default()->Self{Self{prefix:default_socket_prefix(),items:Vec::new(),next_identifier:0,active:None}}
}
#[derive(Clone,Copy,Debug,Serialize,Deserialize,PartialEq,Eq)]
pub enum ItemMove { Up, Down }
impl SocketItemCollection{
    pub fn validate(&self)->R<()>{
        if self.items.len()>64||self.next_identifier<0{return Err(bad("socket collection capacity or identifier"));}
        if self.prefix.len()>32||!self.prefix.ends_with('_')||!self.prefix.as_bytes().first().is_some_and(|x|x.is_ascii_alphabetic())||!self.prefix.bytes().all(|x|x.is_ascii_alphanumeric()||x==b'_'){return Err(bad("invalid dynamic socket identifier prefix"));}
        let mut ids=BTreeSet::new();let mut names=BTreeSet::new();let mut sockets=BTreeSet::new();
        for item in &self.items{
            if item.id<0||item.id>=self.next_identifier||item.name.is_empty()||item.name.len()>256||item.name.contains('\0')||!ids.insert(item.id)||!names.insert(&item.name){return Err(bad("invalid/duplicate dynamic socket item"));}
            if [&item.socket_type,&item.structure_type,&item.domain].into_iter().flatten().any(|s|s.is_empty()||s.len()>64||!s.bytes().all(|x|x.is_ascii_uppercase()||x.is_ascii_digit()||x==b'_')){return Err(bad("invalid dynamic item metadata"));}
            if item.socket_identifiers.len()>16{return Err(bad("dynamic socket side capacity"));}
            for(side,identifier)in &item.socket_identifiers{
                if side.is_empty()||side.len()>64||!side.bytes().all(|x|x.is_ascii_alphanumeric()||matches!(x,b'_'|b':'|b'-'|b'.'))||identifier.len()>64||!identifier.bytes().all(|x|x.is_ascii_alphanumeric()||x==b'_')||!identifier.ends_with(&format!("_{}",item.id))||!sockets.insert((side,identifier)){return Err(bad("invalid or duplicate stable socket identity"));}
            }
        }
        if self.active.is_some_and(|id|!ids.contains(&id)){return Err(bad("active socket item missing"));}
        Ok(())
    }
    pub fn socket_identifier(id:i32)->String{format!("Item_{id}")}
    pub fn identifier_for(&self,id:i32)->R<String>{
        self.validate()?;
        if !self.items.iter().any(|item|item.id==id){return Err(bad("unknown socket item ID"));}
        Ok(format!("{}{id}",self.prefix))
    }
    pub fn identifier_for_side(&self,id:i32,side:&str)->R<&str>{
        self.validate()?;
        self.items.iter().find(|item|item.id==id).and_then(|item|item.socket_identifiers.get(side)).map(String::as_str).ok_or_else(||bad("unknown dynamic socket side/identity"))
    }
    pub fn active_index(&self)->R<Option<usize>>{
        self.validate()?;Ok(self.active.and_then(|id|self.items.iter().position(|item|item.id==id)))
    }
    pub fn set_active_index(&mut self,index:Option<usize>)->R<()>{
        self.validate()?;
        let active=match index{None=>None,Some(i)=>Some(self.items.get(i).ok_or_else(||bad("active item index out of bounds"))?.id)};
        self.active=active;Ok(())
    }
    pub fn add(&mut self,name:String,kind:Kind)->R<i32>{
        self.validate()?;
        if self.items.len()>=64||name.is_empty()||name.len()>256||name.contains('\0')||self.items.iter().any(|i|i.name==name){return Err(bad("invalid or duplicate socket item name"));}
        let id=self.next_identifier;let next=id.checked_add(1).ok_or_else(||bad("socket identity exhausted"))?;
        self.items.push(SocketItem{id,name,kind,socket_type:None,structure_type:None,domain:None,socket_identifiers:BTreeMap::new()});self.next_identifier=next;self.active=Some(id);Ok(id)
    }
    pub fn rename(&mut self,id:i32,name:String)->R<()>{
        self.validate()?;
        if name.is_empty()||name.len()>256||name.contains('\0')||self.items.iter().any(|i|i.id!=id&&i.name==name){return Err(bad("invalid or duplicate socket item name"));}
        self.items.iter_mut().find(|i|i.id==id).ok_or_else(||bad("unknown socket item ID"))?.name=name;Ok(())
    }
    pub fn remove(&mut self,id:i32)->R<SocketItem>{
        self.validate()?;
        let i=self.items.iter().position(|item|item.id==id).ok_or_else(||bad("unknown socket item ID"))?;
        let removed=self.items.remove(i);
        if self.active==Some(id){self.active=self.items.get(i.min(self.items.len().saturating_sub(1))).map(|x|x.id);}
        Ok(removed)
    }
    pub fn move_index(&mut self,from:usize,to:usize)->R<bool>{
        self.validate()?;
        if from>=self.items.len()||to>=self.items.len(){return Err(bad("socket move index out of bounds"));}
        if from==to{return Ok(false);}
        let item=self.items.remove(from);self.items.insert(to,item);Ok(true)
    }
    /// Mirrors the common Blender item move operator once an explicit node
    /// context and collection are supplied. Boundary and absent active item
    /// are no-ops; an absent node is a context error handled by the caller.
    pub fn move_active(&mut self,dir:ItemMove)->R<bool>{
        let Some(i)=self.active_index()?else{return Ok(false);};
        let j=match dir{ItemMove::Up=>i.checked_sub(1),ItemMove::Down=>i.checked_add(1).filter(|j|*j<self.items.len())};
        let Some(j)=j else{return Ok(false);};
        self.items.swap(i,j);Ok(true)
    }
}

#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct Wire{#[serde(default)]pub node:Option<String>,pub port:String}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(tag="source",content="value",rename_all="snake_case")]
pub enum Binding{Literal(V),Link(Wire)}

#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct OutputPort{pub kind:Kind,#[serde(default)]pub selector:Option<String>}
#[derive(Clone,Debug,Serialize,Deserialize)]
#[serde(tag="op",rename_all="snake_case")]
pub enum Op{
    Catalog{bl_idname:String,outputs:BTreeMap<String,OutputPort>},
    Group{graph:Box<Graph>},
    Repeat{graph:Box<Graph>,iterations:u32},
    Foreach{graph:Box<Graph>,domain:String},
}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct GraphNode{pub id:String,pub operation:Op,pub sockets:BTreeMap<String,Binding>}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct Graph{
    pub inputs:BTreeMap<String,Kind>,
    pub nodes:Vec<GraphNode>,
    pub outputs:BTreeMap<String,Wire>,
}

struct Budget{remaining:usize}
impl Budget{
    fn spend(&mut self,c:usize)->R<()>{
        self.remaining=self.remaining.checked_sub(c).ok_or_else(||bad("graph work budget exhausted"))?;Ok(())
    }
    fn value(&mut self,v:&V)->R<()>{
        let finite=|v:&[f64]|v.iter().all(|v|v.is_finite());
        let n=match v{
            V::Float(x) if !x.is_finite()=>return Err(bad("non-finite float")),
            V::Vec3(x) if !finite(x)=>return Err(bad("non-finite vector")),
            V::Vec2(x) if !finite(x)=>return Err(bad("non-finite vector2")),
            V::Vec4(x) if !finite(x)=>return Err(bad("non-finite vector4")),
            V::Menu{selected,items}=>crate::w2_dynamics::validate_menu(*selected,items).map_err(bad)?,
            V::Quat(x) if !finite(x)=>return Err(bad("non-finite rotation")),
            V::Matrix4(x) if !finite(x)=>return Err(bad("non-finite matrix")),
            V::Color(x) if !x.iter().all(|v|v.is_finite())=>return Err(bad("non-finite color")),
            V::Geometry(m)=>mesh_cost(m)?,
            V::List{element,values}=>crate::w2_lists::validate(*element,values).map_err(bad)?,
            V::Instances{mesh,locations,rotations,scales}=>{
                if locations.len()!=rotations.len()||locations.len()!=scales.len()||locations.iter().chain(rotations).chain(scales).flatten().any(|v|!v.is_finite()){return Err(bad("invalid instances"))}
                mesh_cost(mesh)?.saturating_add(locations.len().saturating_mul(9))
            }
            V::Grid{dims,voxel_size,origin,values}=>{
                if !voxel_size.is_finite()||*voxel_size<=0.||!finite(origin)||!finite(values)||dims.iter().try_fold(1usize,|x,&v|x.checked_mul(v))!=Some(values.len()){return Err(bad("invalid grid"))}
                values.len()
            }
            V::Bytes(v)=>v.len(),V::Text(s)=>s.len(),V::Bundle(m)=>m.iter().map(|(k,v)|k.len().saturating_add(v.len())).fold(0,usize::saturating_add),
            V::InvalidInput(s)=>return Err(bad(s)),V::Drawing{..}|V::Layers(_)|V::Body(_)|V::Zone{..}=>return Err(bad("unsupported graph value")),
            _=>1,
        };
        self.spend(n.max(1))
    }
}
fn ports(op:&Op)->BTreeSet<&str>{match op{Op::Catalog{outputs,..}=>outputs.keys().map(String::as_str).collect(),Op::Group{graph}|Op::Repeat{graph,..}=>graph.outputs.keys().map(String::as_str).collect(),Op::Foreach{..}=>BTreeSet::from(["Geometry","Main"])}}
impl Graph{
    /// Import through the caller's serde codec. Enforce MAX_JSON at byte-stream
    /// boundaries before constructing a decoder; the evaluator independently
    /// validates the decoded graph.
    pub fn import<'de,D:serde::Deserializer<'de>>(codec:D)->Result<Self,D::Error>{
        Self::deserialize(codec)
    }
    fn output_kind(&self,name:&str,depth:usize)->Option<Kind>{
        if depth>=16{return None}
        let w=self.outputs.get(name)?;
        match &w.node{
            None=>self.inputs.get(&w.port).copied(),
            Some(id)=>{
                match &self.nodes.iter().find(|n|n.id==*id)?.operation{
                    Op::Catalog{outputs,..}=>Some(outputs.get(&w.port)?.kind),
                    Op::Group{graph}|Op::Repeat{graph,..}=>graph.output_kind(&w.port,depth+1),
                    Op::Foreach{..}if matches!(w.port.as_str(),"Geometry"|"Main")=>Some(Kind::Geometry),
                    _=>None,
                }
            }
        }
    }
    pub fn evaluate(&self,inputs:&Values)->R<Values>{
        self.run(inputs,&mut Budget{remaining:WORK},0)
    }
    fn run(&self,inputs:&Values,budget:&mut Budget,depth:usize)->R<Values>{
        if depth>=16||self.nodes.len()>256||self.inputs.len()>64||self.outputs.len()>64||inputs.len()!=self.inputs.len(){return Err(bad("graph size or depth"))}
        for (k,t) in &self.inputs{
            let v=inputs.get(k).ok_or_else(||bad(format!("missing input {k}")))?;
            if !t.accepts(v){return Err(bad(format!("input type mismatch: {k}")))}budget.value(v)?;
        }
        let mut ids=BTreeMap::new();for (i,n) in self.nodes.iter().enumerate(){
            if n.id.is_empty()||n.sockets.len()>128||ids.insert(n.id.as_str(),i).is_some(){return Err(bad("duplicate node ID or oversized node"))}
        }
        let validate=|w:&Wire|->R<Option<usize>>{
            if let Some(id)=&w.node{
                let &i=ids.get(id.as_str()).ok_or_else(||bad("unknown link source"))?;
                if !ports(&self.nodes[i].operation).contains(w.port.as_str()){return Err(bad("unknown source output port"))}
                Ok(Some(i))
            }else if self.inputs.contains_key(&w.port){Ok(None)}else{Err(bad("unknown group input"))}
        };
        for w in self.outputs.values(){validate(w)?;}
        let mut waiting=vec![0usize;self.nodes.len()];let mut users=vec![Vec::<usize>::new();self.nodes.len()];
        for (i,n) in self.nodes.iter().enumerate(){for b in n.sockets.values(){if let Binding::Link(w)=b{if let Some(j)=validate(w)?{waiting[i]+=1;users[j].push(i);}}}}
        let mut ready:BTreeSet<_>=waiting.iter().enumerate().filter_map(|(i,&n)|(n==0).then_some(i)).collect();
        let mut cache=BTreeMap::<String,Values>::new();
        let resolve=|w:&Wire,cache:&BTreeMap<String,Values>|->R<V>{
            (if let Some(id)=&w.node{cache.get(id).and_then(|o|o.get(&w.port))}else{inputs.get(&w.port)}).cloned().ok_or_else(||bad("unresolved wire"))
        };
        while let Some(i)=ready.pop_first(){
            budget.spend(1)?;
            let n=&self.nodes[i];let mut parameters=Values::new();
            for(k,b)in &n.sockets{
                let v=match b{Binding::Literal(v)=>v.clone(),Binding::Link(w)=>resolve(w,&cache)?};budget.value(&v)?;parameters.insert(k.clone(),v);
            }
            let outputs=match &n.operation{
                Op::Group{graph}=>graph.run(&parameters,budget,depth+1)?,
                Op::Repeat{graph,iterations}=>{
                    if *iterations>10000||!graph.outputs.keys().eq(parameters.keys())||parameters.contains_key("Iteration"){return Err(bad("invalid repeat state schema or count"))}
                    for(k,v)in &parameters{
                        if !graph.inputs.get(k).is_some_and(|t|t.accepts(v)){return Err(bad("repeat input type mismatch"))}
                        budget.value(v)?;
                    }
                    let mut state=parameters;
                    for i in 0..*iterations{
                        budget.spend(1)?;
                        let mut step=state.clone();
                        if graph.inputs.contains_key("Iteration"){step.insert("Iteration".into(),V::Int(i as i64));}
                        let next=graph.run(&step,budget,depth+1)?;
                        if next.iter().any(|(k,v)|!graph.inputs.get(k).is_some_and(|ty|ty.accepts(v))){return Err(bad("repeat state changed type"))}
                        state=next;
                    }
                    state
                },
                Op::Foreach{graph,domain}=>{
                    use crate::fields::mesh_fields::{foreach,Domain,Expr,Value};
                    let mut fixed=parameters;
                    let Some(V::Geometry(m))=fixed.remove("Geometry")else{return Err(bad("foreach needs geometry input"))};
                    let sel=match fixed.remove("Selection"){None=>Expr::Constant(Value::Bool(true)),Some(V::Bool(v))=>Expr::Constant(Value::Bool(v)),Some(V::Text(name))=>Expr::NamedTyped(name,Value::Bool(false)),_=>return Err(bad("invalid foreach selection"))};
                    let d=Domain::parse(domain).ok_or_else(||bad("invalid foreach domain"))?;
                    if !matches!(d,Domain::Point|Domain::Edge|Domain::Face){return Err(bad("unsupported foreach mesh domain"))}
                    if graph.inputs.get("Element")!=Some(&Kind::Geometry)||fixed.contains_key("Element")||fixed.contains_key("Index")||graph.outputs.len()!=1||!graph.outputs.contains_key("Geometry"){return Err(bad("foreach body schema"))}
                    let r=foreach::run(&m,d,&sel,&[],&[],|i|{
                        let mut p=fixed.clone();p.insert("Element".into(),V::Geometry(i.element));
                        if graph.inputs.contains_key("Index"){p.insert("Index".into(),V::Int(i.index as i64));}
                        let mut outputs=graph.run(&p,budget,depth+1)?;
                        let Some(V::Geometry(g))=outputs.remove("Geometry")else{return Err(bad("foreach generated output must be geometry"))};
                        Ok(foreach::Outputs{main:Vec::new(),generated:g})
                    })?;
                    budget.value(&V::Geometry(r.generated.clone()))?;
                    Values::from([("Geometry".into(),V::Geometry(r.generated)),("Main".into(),V::Geometry(r.main))])
                }
                Op::Catalog{bl_idname,outputs}=>{
                    if outputs.len()>32||outputs.is_empty(){return Err(bad("invalid catalog output schema"))}
                    // User-owned context must explicitly provide actual data. Disallow
                    // the historical synthetic Mesh defaults in graph import mode.
                    if bl_idname.starts_with("GeometryNode") && n.sockets.is_empty()
                        && !crate::w2_primitives::curves::handles(bl_idname)
                        && !matches!(bl_idname.as_str(),
                            "GeometryNodeMeshIcoSphere" | "GeometryNodeMeshCone" | "GeometryNodeMeshCylinder" | "GeometryNodeMeshUVSphere"
                            | "GeometryNodeMeshGrid" | "GeometryNodeMeshCube" | "GeometryNodeMeshCircle" | "GeometryNodeMeshLine")
                    {return Err(bad("geometry catalog inputs must be explicit"))}
                    let mut out=Values::new();
                    for (port,desc) in outputs{
                        let mut p=parameters.clone();
                        if let Some(s)=&desc.selector{p.insert("Output".into(),V::Text(s.clone()));}
                        let value=eval_blender_node(bl_idname,&p).ok_or_else(||bad(format!("unsupported catalog node {bl_idname}")))?;
                        if let V::InvalidInput(reason)=&value{return Err(bad(format!("node {bl_idname}: {reason}")));}
                        if !desc.kind.accepts(&value){return Err(bad(format!("node {bl_idname} result does not match declared output {port}")))}
                        budget.value(&value)?;out.insert(port.clone(),value);
                    }
                    out
                }
            };
            cache.insert(n.id.clone(),outputs);
            for &j in &users[i]{waiting[j]-=1;if waiting[j]==0{ready.insert(j);}}
        }
        if cache.len()!=self.nodes.len(){return Err(bad("cycle detected"))}
        let mut out=Values::new();for(name,w)in &self.outputs{let v=resolve(w,&cache)?;budget.value(&v)?;out.insert(name.clone(),v);}
        Ok(out)
    }
}

/// Stable identity of an explicitly baked node/zone sample. The caller changes
/// revision when a structural edit invalidates the schema. Input value changes
/// at the same revision deliberately do not overwrite a stored bake.
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq,Eq)]
pub struct BakeKey {
    pub graph: String,
    pub node: String,
    pub revision: u64,
    pub frame: i64,
}
#[derive(Clone,Debug,Serialize,Deserialize)]
struct BakeEntry{key:BakeKey,values:Values}
#[derive(Clone,Debug,Serialize,Deserialize)]
pub struct BakeStore{version:u32,entries:Vec<BakeEntry>}
impl Default for BakeStore{fn default()->Self{Self{version:1,entries:Vec::new()}}}
impl BakeStore{
    fn validate_key(k:&BakeKey)->R<()>{
        if k.graph.is_empty()||k.node.is_empty()||k.graph.len()>256||k.node.len()>256{return Err(bad("invalid bake key"))}Ok(())
    }
    fn validate(&self)->R<()>{
        if self.version!=1||self.entries.len()>128{return Err(bad("bake schema version or capacity"))}
        let mut budget=Budget{remaining:WORK};
        for(i,r)in self.entries.iter().enumerate(){
            Self::validate_key(&r.key)?;
            if self.entries[..i].iter().any(|e|e.key==r.key)||r.values.is_empty()||r.values.len()>64{return Err(bad("duplicate or invalid bake"))}
            for v in r.values.values(){budget.value(v)?;}
        }
        Ok(())
    }
    /// Codec is caller-controlled, so no arbitrary file/network access.
    pub fn import<'de,D:serde::Deserializer<'de>>(codec:D)->Result<Self,D::Error>{
        use serde::de::Error;
        let s=Self::deserialize(codec)?;s.validate().map_err(D::Error::custom)?;Ok(s)
    }
    pub fn get(&self,key:&BakeKey)->R<Option<Values>>{
        Self::validate_key(key)?;self.validate()?;
        Ok(self.entries.iter().find(|r|&r.key==key).map(|r|r.values.clone()))
    }
    /// Evaluate the graph live until the exact sample has been explicitly baked.
    /// A hit bypasses reevaluation of the source inputs, as Blender Bake does.
    pub fn evaluate(&self,key:&BakeKey,graph:&Graph,inputs:&Values)->R<Values>{
        if let Some(v)=self.get(key)?{
            if !v.keys().eq(graph.outputs.keys())||v.iter().any(|(k,v)|!graph.output_kind(k,0).is_some_and(|t|t.accepts(v))){return Err(bad("bake output schema changed; use a new revision"))}
            Ok(v)
        }else{graph.evaluate(inputs)}
    }
    /// Compute atomically before committing. A failed operation leaves previous
    /// snapshots untouched. Re-baking the exact key replaces only that sample.
    pub fn bake(&mut self,key:BakeKey,graph:&Graph,inputs:&Values)->R<Values>{
        Self::validate_key(&key)?;self.validate()?;
        let values=graph.evaluate(inputs)?;
        let mut staged=self.clone();
        if let Some(i)=staged.entries.iter().position(|r|r.key==key){staged.entries[i].values=values.clone();}
        else{staged.entries.push(BakeEntry{key,values:values.clone()});}
        staged.validate()?;*self=staged;Ok(values)
    }
    pub fn delete(&mut self,key:&BakeKey)->R<bool>{
        Self::validate_key(key)?;self.validate()?;
        let before=self.entries.len();self.entries.retain(|r|&r.key!=key);Ok(self.entries.len()!=before)
    }
    pub fn remove_revision(&mut self,graph:&str,node:&str,revision:u64)->R<usize>{
        self.validate()?;
        let old=self.entries.len();self.entries.retain(|r|r.key.graph!=graph||r.key.node!=node||r.key.revision!=revision);Ok(old-self.entries.len())
    }
    pub fn len(&self)->usize{self.entries.len()}
    pub fn is_empty(&self)->bool{self.entries.is_empty()}
}
