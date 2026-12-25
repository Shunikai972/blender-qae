#![forbid(unsafe_code)]
use aether_nodes::{eval_blender_node,CatalogValue as V};
use aether_nodes::catalog_graph::{Graph,GraphNode,Op,Kind,OutputPort,Binding,Wire};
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
struct Case{name:String,node:String,mesh:Raw,mode:String,selection:Value,offset:Option<Value>,scale:Value,individual:Option<bool>,post:Option<String>}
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
type R<T>=Result<T,Box<dyn std::error::Error>>;
fn field(v:Value)->R<V>{
    Ok(match v{
        Value::Bool(v)=>V::Bool(v),Value::String(v)=>V::Text(v),
        Value::Number(v)=>V::Float(v.as_f64().ok_or("numeric fixture")?),
        Value::Array(v)=>{let vec=v.iter().map(|x|x.as_f64().ok_or("vector fixture")).collect::<Result<Vec<_>,_>>()?;V::Vec3(vec.try_into().map_err(|_|"vector size")?)},
        _=>return Err("invalid field fixture".into())
    })
}
fn wire(node:&str,port:&str)->Wire{Wire{node:Some(node.into()),port:port.into()}}
fn graph_extrude(p:BTreeMap<String,V>,post:&str)->R<V>{
    let mut sockets=BTreeMap::new();for(k,v)in p{sockets.insert(k,Binding::Literal(v));}
    let first=GraphNode{id:"extrude".into(),operation:Op::Catalog{bl_idname:"GeometryNodeExtrudeMesh".into(),
        outputs:BTreeMap::from([("Mesh".into(),OutputPort{kind:Kind::Geometry,selector:Some("Mesh".into())}),("Top".into(),OutputPort{kind:Kind::List,selector:Some("Top".into())})])},sockets};
    let (bl,geom)=match post{"top_offset"=>("GeometryNodeSetPosition","Geometry"),"top_flip"=>("GeometryNodeFlipFaces","Mesh"),_=>return Err("unknown post graph operation".into())};
    let mut next=BTreeMap::from([(geom.into(),Binding::Link(wire("extrude","Mesh"))),("Selection".into(),Binding::Link(wire("extrude","Top")))]);
    if post=="top_offset"{next.insert("Offset".into(),Binding::Literal(V::Vec3([0.5,0.25,-0.125])));}
    let second=GraphNode{id:"post".into(),operation:Op::Catalog{bl_idname:bl.into(),outputs:BTreeMap::from([("Mesh".into(),OutputPort{kind:Kind::Geometry,selector:None})])},sockets:next};
    let graph=Graph{inputs:BTreeMap::new(),nodes:vec![first,second],outputs:BTreeMap::from([("Geometry".into(),wire("post","Mesh"))])};
    use serde::de::IntoDeserializer;
    let encoded=serde_json::to_value(&graph)?;
    let restored=Graph::import(encoded.into_deserializer())?;
    let mut evaluated=restored.evaluate(&BTreeMap::new())?;
    evaluated.remove("Geometry").ok_or_else(||"post-graph geometry absent".into())
}
fn main()->R<()>{
    let cases:Vec<Case>=serde_json::from_reader(std::io::stdin().lock())?;
    let mut out=BTreeMap::<String,Value>::new();
    for c in cases{
        let mut p=BTreeMap::from([
            ("Mesh".into(),V::Geometry(mesh(c.mesh))),("Mode".into(),V::Text(c.mode)),
            ("Selection".into(),field(c.selection)?),("Offset Scale".into(),field(c.scale)?),
            ("Top Attribute".into(),V::Text("check_top".into())),("Side Attribute".into(),V::Text("check_side".into()))]);
        if let Some(v)=c.offset{p.insert("Offset".into(),field(v)?);}
        if let Some(v)=c.individual{p.insert("Individual".into(),V::Bool(v));}
        let v=if let Some(post)=c.post{match graph_extrude(p,&post){Ok(v)=>v,Err(e)=>V::InvalidInput(e.to_string())}}else{eval_blender_node(&c.node,&p).ok_or("mesh node absent")?};
        out.insert(c.name,match v{V::Geometry(m)=>shape(m),V::InvalidInput(s)=>json!({"invalid":s}),_=>json!({"unexpected_type":true})});
    }
    println!("{}",serde_json::to_string(&out)?);Ok(())
}

