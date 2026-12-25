#![forbid(unsafe_code)]
use aether_nodes::{eval_blender_node,CatalogValue as V};
use aether_geometry::{Mesh,Face,CustomAttribute,UvLayer};
use serde::Deserialize;
use serde_json::{json,Value};
use std::collections::BTreeMap;
#[derive(Deserialize)]
struct Raw{
    vertices:Vec<[f64;3]>,edges:Vec<[u32;2]>,faces:Vec<Vec<u32>>,
    attributes:Vec<CustomAttribute>,
    #[serde(default)]uvs:Vec<Vec<[f32;2]>>,
    #[serde(default)]materials:Vec<String>,
    #[serde(default)]face_material:Vec<u32>,
    #[serde(default)]smooth:Vec<bool>,
}
#[derive(Deserialize)]
struct Case{name:String,node:String,mesh:Raw,sockets:BTreeMap<String,V>}
fn mesh(raw:Raw)->Mesh{
    let faces=raw.faces.into_iter().enumerate().map(|(i,vertices)|Face{vertices,material_index:raw.face_material.get(i).copied().unwrap_or(0),smooth:raw.smooth.get(i).copied().unwrap_or(false)}).collect();
    let mut m=Mesh::new("source",raw.vertices,faces);m.edges=raw.edges;m.custom_attributes=raw.attributes;m.material_slots=raw.materials;
    if !raw.uvs.is_empty(){m.uv_layers.push(UvLayer{name:"ProbeUV".into(),face_corner_uvs:raw.uvs});}
    m
}
fn shape(m:Mesh)->Value{
    let attrs=m.custom_attributes.iter().map(|a|(a.name.clone(),json!([a.domain,a.values]))).collect::<BTreeMap<_,_>>();
    let uvs=m.uv_layers.iter().find(|x|x.name=="ProbeUV").map(|x|x.face_corner_uvs.clone()).unwrap_or_default();
    json!({"verts":m.vertices,"edges":m.edges,"faces":m.faces.iter().map(|f|f.vertices.clone()).collect::<Vec<_>>(),
        "attributes":attrs,"uvs":uvs,"materials":m.faces.iter().map(|f|f.material_index).collect::<Vec<_>>(),
        "smooth":m.faces.iter().map(|f|f.smooth).collect::<Vec<_>>(),"face_normals":m.face_normals})
}
fn main()->Result<(),Box<dyn std::error::Error>>{
    let cases:Vec<Case>=serde_json::from_reader(std::io::stdin().lock())?;
    let mut out=BTreeMap::<String,Value>::new();
    for c in cases{
        let mut p=c.sockets;
        p.insert(if c.node=="GeometryNodeFlipFaces"{"Mesh".into()}else{"Geometry".into()},V::Geometry(mesh(c.mesh)));
        let v=eval_blender_node(&c.node,&p).ok_or("mesh node absent")?;
        out.insert(c.name,match v{V::Geometry(m)=>shape(m),V::InvalidInput(s)=>json!({"invalid":s}),_=>json!({"unexpected_type":true})});
    }
    println!("{}",serde_json::to_string(&out)?);Ok(())
}

