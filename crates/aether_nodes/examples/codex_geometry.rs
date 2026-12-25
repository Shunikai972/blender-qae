#![forbid(unsafe_code)]
//! JSON batch -> actual public evaluator. Each fixture supplies the same mesh,
//! attributes, and sockets as the independently constructed Blender node tree.
use aether_geometry::{Face, Mesh, CustomAttribute};
use aether_nodes::{eval_blender_node, CatalogValue as V};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Deserialize)]
struct Operand{vertices:Vec<[f64;3]>,faces:Vec<Vec<u32>>,#[serde(default)] edges:Vec<[u32;2]>}
#[derive(Deserialize)]
struct Stage{ start:[f64;3], offset:[f64;3], count:usize, rotation:[f64;3], scale:[f64;3] }
#[derive(Deserialize)]
struct Case {
    name: String, node: String, vertices: Vec<[f64;3]>, faces: Vec<Vec<u32>>,
    #[serde(default)] edges: Vec<[u32;2]>,
    #[serde(default)] attributes: Vec<CustomAttribute>,
    sockets: BTreeMap<String,V>, input:String, #[serde(default)] stages:Vec<Stage>, #[serde(default)] other:Option<Operand>,
}
fn main()->Result<(),Box<dyn std::error::Error>>{
    let cases:Vec<Case>=serde_json::from_reader(std::io::stdin().lock())?;
    let mut out=BTreeMap::<String,Value>::new();
    for c in cases{
        let mut m=Mesh::new("fixture",c.vertices,c.faces.into_iter().map(|vertices|Face{vertices,smooth:false,material_index:0}).collect());
        if !c.edges.is_empty(){m.edges=c.edges;}
        m.custom_attributes=c.attributes;
        let mut params=c.sockets;
        if let Some(other)=c.other{
            let mut aux=Mesh::new("other",other.vertices,other.faces.into_iter().map(|vertices|Face{vertices,smooth:false,material_index:0}).collect());
            if !other.edges.is_empty(){aux.edges=other.edges;}
            params.insert(if c.node=="GeometryNodeCurveToMesh"{"Profile Curve"}else{"Mesh 2"}.into(),V::Geometry(aux));
        }
        if c.input=="InstancePrototype"{
            let mut proto=V::Geometry(m);
            for s in c.stages{
                let p=Mesh::new("points",(0..s.count).map(|i|std::array::from_fn(|j|s.start[j]+i as f64*s.offset[j])).collect(),vec![]);
                let sockets=BTreeMap::from([("Instance".into(),proto),("Points".into(),V::Geometry(p)),("Rotation".into(),V::Vec3(s.rotation)),("Scale".into(),V::Vec3(s.scale))]);
                proto=eval_blender_node("GeometryNodeInstanceOnPoints",&sockets).ok_or("instance stage did not run")?;
            }
            params.insert("Geometry".into(),proto);
        }else if c.input!="Volume"{params.insert(c.input,V::Geometry(m));}
        let result=match eval_blender_node(&c.node,&params){
            Some(V::Geometry(m))=>json!({"verts":m.vertices,"edges":m.edges,"faces":m.faces.iter().map(|f|&f.vertices).collect::<Vec<_>>(),
                "attributes":m.custom_attributes.into_iter().map(|a|(a.name,a.values)).collect::<BTreeMap<_,_>>() }),
            Some(V::InvalidInput(reason))=>json!({"invalid":reason}),
            Some(V::Vec3(v))=>json!({"vector":v}),
            Some(V::Quat(v))=>json!({"quaternion":v}),
            o=>return Err(format!("{}: unexpected {:?}",c.name,o).into())
        };
        if out.insert(c.name,result).is_some(){return Err("duplicate fixture identifier".into());}
    }
    println!("{}",serde_json::to_string(&out)?); Ok(())
}
