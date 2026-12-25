#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face,CustomAttribute};
use aether_nodes::{eval_blender_node,CatalogValue as V,catalog_graph::{Graph,BakeKey,BakeStore}};
use serde::Deserialize;
use serde_json::{json,Value};
use std::collections::BTreeMap;
#[derive(Deserialize)]
struct MeshInput{vertices:Vec<[f64;3]>,#[serde(default)]edges:Vec<[u32;2]>,#[serde(default)]faces:Vec<Vec<u32>>,#[serde(default)]attributes:Vec<CustomAttribute>}
impl MeshInput{fn mesh(self)->Mesh{let mut m=Mesh::new("source",self.vertices,self.faces.into_iter().map(|vertices|Face{vertices,smooth:false,material_index:0}).collect());
    if !self.edges.is_empty(){m.edges=self.edges;}m.custom_attributes=self.attributes;m}}
#[derive(Deserialize)]
struct Case{name:String,node:String,mesh:MeshInput,sockets:BTreeMap<String,V>,#[serde(default)]queries:Vec<i64>,#[serde(default)]set_node:Option<String>,#[serde(default)]set_sockets:BTreeMap<String,V>}
fn json_value(v:V)->Value{
    match v{
        V::Float(v)=>json!(v),V::Int(v)=>json!(v),V::Bool(v)=>json!(v),V::Vec3(v)=>json!(v),
        V::Geometry(m)=>json!({"verts":m.vertices,"edges":m.edges,"faces":m.faces.iter().map(|f|&f.vertices).collect::<Vec<_>>(),
        "attributes":m.custom_attributes.into_iter().map(|a|(a.name,(a.domain,a.values))).collect::<BTreeMap<_,_>>() }),
        V::InvalidInput(s)=>json!({"invalid":s}),_=>json!({"unexpected":true})
    }
}
fn request(c:Case)->Result<Value,Box<dyn std::error::Error>>{
    let mut m=c.mesh.mesh();
    if let Some(id)=c.set_node{
        let mut p=c.set_sockets;p.insert("Curve".into(),V::Geometry(m));
        let v=eval_blender_node(&id,&p).ok_or("missing set node")?;
        let V::Geometry(updated)=v else{return Ok(json_value(v))};m=updated;
    }
    let mut p=c.sockets;
    p.insert((if c.node=="GeometryNodeTriangulate"{"Mesh"}else{"Curve"}).into(),V::Geometry(m));
    if c.queries.is_empty(){return Ok(json_value(eval_blender_node(&c.node,&p).ok_or("missing node")?))}
    let mut rows=Vec::new();
    for q in c.queries{
        p.insert("Index".into(),V::Int(q));rows.push(json_value(eval_blender_node(&c.node,&p).ok_or("missing node")?));
    }
    Ok(json!(rows))
}
#[derive(Deserialize)]
struct BakeCase{graph:Graph,mesh:MeshInput}
fn key()->BakeKey{BakeKey{graph:"bake_fixture".into(),node:"bake".into(),revision:1,frame:1}}
fn inputs(c:&Mesh,changed:bool)->BTreeMap<String,V>{BTreeMap::from([("Geometry".into(),V::Geometry(c.clone())),("Count".into(),V::Int(if changed{99}else{37})),("Offset".into(),V::Vec3(if changed{[9.,0.,0.]}else{[1.,0.,0.]}))])}
fn val(v:BTreeMap<String,V>)->Result<Value,Box<dyn std::error::Error>>{
    let Some(V::Geometry(m))=v.get("Geometry")else{return Err("missing geometry".into())};
    let Some(V::Int(count))=v.get("Count")else{return Err("missing count".into())};
    Ok(json!({"verts":m.vertices,"count":count}))
}
fn main()->Result<(),Box<dyn std::error::Error>>{
    let mode=std::env::args().nth(1).unwrap_or_default();
    if mode=="bake-create"{
        let c:BakeCase=serde_json::from_reader(std::io::stdin().lock())?;
        let mesh=c.mesh.mesh();let mut store=BakeStore::default();
        let before=val(store.evaluate(&key(),&c.graph,&inputs(&mesh,false))?)?;
        let baked=val(store.bake(key(),&c.graph,&inputs(&mesh,false))?)?;
        let changed=val(store.evaluate(&key(),&c.graph,&inputs(&mesh,true))?)?;
        println!("{}",json!({"before":before,"baked":baked,"changed":changed,"snapshot":store}));return Ok(())
    }
    if mode=="bake-reopen"{
        #[derive(Deserialize)]struct Reopen{case:BakeCase,snapshot:Value}
        let c:Reopen=serde_json::from_reader(std::io::stdin().lock())?;
        let raw=serde_json::to_vec(&c.snapshot)?;
        if raw.len()>aether_nodes::catalog_graph::MAX_JSON{return Err("oversized snapshot".into())}
        let mut codec=serde_json::Deserializer::from_slice(&raw);let mut store=BakeStore::import(&mut codec)?;codec.end()?;
        let mesh=c.case.mesh.mesh();
        let reopened=val(store.evaluate(&key(),&c.case.graph,&inputs(&mesh,true))?)?;
        if !store.delete(&key())?{return Err("missing bake".into())}
        let deleted=val(store.evaluate(&key(),&c.case.graph,&inputs(&mesh,true))?)?;
        println!("{}",json!({"reopened":reopened,"deleted":deleted}));return Ok(())
    }
    let cases:Vec<Case>=serde_json::from_reader(std::io::stdin().lock())?;
    let mut out=BTreeMap::new();for c in cases{let name=c.name.clone();out.insert(name,request(c)?);}
    println!("{}",serde_json::to_string(&out)?);Ok(())
}
