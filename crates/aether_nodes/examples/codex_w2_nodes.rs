//! Exercise the public catalog with complete inputs and compare typed outputs.
use aether_nodes::{eval_blender_node,CatalogValue as V};
use aether_geometry::{Mesh,Face,CustomAttribute};
use serde::Deserialize;
use serde_json::{json,Value};
use std::collections::BTreeMap;

#[derive(Clone,Deserialize)]
struct InputMesh {
    vertices:Vec<[f64;3]>,edges:Vec<[u32;2]>,faces:Vec<Vec<u32>>,
    attributes:Vec<CustomAttribute>,
}
impl InputMesh{
    fn mesh(self)->Mesh{
        let mut m=Mesh::new("source",self.vertices,self.faces.into_iter().map(|vertices|Face{vertices,smooth:false,material_index:0}).collect());
        m.edges=self.edges;m.custom_attributes=self.attributes;m
    }
}
#[derive(Deserialize)]
struct Case{
    name:String,node:String,mesh:InputMesh,
    #[serde(default)] other:Option<InputMesh>,
    sockets:BTreeMap<String,V>,
    #[serde(default)] graph:Option<aether_nodes::catalog_graph::Graph>
}
fn main()->Result<(),Box<dyn std::error::Error>>{
    let cases:Vec<Case>=serde_json::from_reader(std::io::stdin().lock())?;
    let mut out=BTreeMap::<String,Value>::new();
    for c in cases{
        let mut p=c.sockets;
        p.insert("Geometry".into(),V::Geometry(c.mesh.mesh()));
        if let Some(graph)=c.graph{
            let bytes=serde_json::to_vec(&graph)?;
            if bytes.len()>aether_nodes::catalog_graph::MAX_JSON{return Err("graph byte budget exceeded".into());}
            let mut codec=serde_json::Deserializer::from_slice(&bytes);
            let graph=aether_nodes::catalog_graph::Graph::import(&mut codec)?;
            codec.end()?;
            let result=graph.evaluate(&p)?;
            let V::Geometry(m)=result.get("Geometry").ok_or("missing output mesh")? else{return Err("bad output mesh type".into())};
            let Some(V::Int(count))=result.get("Count")else{return Err("missing count".into())};
            out.insert(c.name,json!({"verts":m.vertices,"edges":m.edges,"faces":m.faces.iter().map(|f|&f.vertices).collect::<Vec<_>>(),
                "attributes":m.custom_attributes.iter().map(|a|(&a.name,(&a.domain,&a.values))).collect::<BTreeMap<_,_>>(),"Count":count}));
            continue;
        }
        if let Some(other)=c.other{p.insert("Geometry_1".into(),V::Geometry(other.mesh()));}
        let result=match eval_blender_node(&c.node,&p){
            Some(V::Geometry(m))=>json!({"verts":m.vertices,"edges":m.edges,"faces":m.faces.iter().map(|f|&f.vertices).collect::<Vec<_>>(),
                "attributes":m.custom_attributes.into_iter().map(|a|(a.name,(a.domain,a.values))).collect::<BTreeMap<_,_>>() }),
            Some(V::Int(i))=>json!({"int":i}),
            Some(V::Float(f))=>json!({"float":f}),
            Some(V::Bool(b))=>json!({"bool":b}),
            Some(V::InvalidInput(reason))=>json!({"invalid":reason}),
            other=>return Err(format!("{}: unexpected {:?}",c.name,other).into())
        };
        if out.insert(c.name,result).is_some(){return Err("duplicate case name".into());}
    }
    println!("{}",serde_json::to_string(&out)?);Ok(())
}
