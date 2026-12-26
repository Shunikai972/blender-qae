//! R10 differential native entrypoint draft, not compiled.
#![forbid(unsafe_code)]
use aether_nodes::{CatalogValue as V};
use aether_nodes::catalog_graph::{Graph,GraphNode,Op,Kind,OutputPort,Binding,Wire};
use aether_geometry::{Mesh,AttributeValues};
use serde::Deserialize;
use serde_json::{json,Value};
use std::collections::BTreeMap;
type R<T>=Result<T,Box<dyn std::error::Error>>;
#[derive(Deserialize)]
struct Case{name:String,node:String,properties:BTreeMap<String,String>,sockets:BTreeMap<String,V>}
fn wire(node:&str,port:&str)->Wire{Wire{node:Some(node.into()),port:port.into()}}
fn literal(v:V)->Binding{Binding::Literal(v)}
fn port(kind:Kind,selector:&str)->OutputPort{OutputPort{kind,selector:Some(selector.into())}}
fn parameters(c:&Case)->R<BTreeMap<String,V>>{
    let mut p=c.sockets.clone();
    for(k,v)in &c.properties{
        let name=match k.as_str(){"fill_type"=>"Fill Type",_=>return Err("unknown fixture RNA property".into())};
        p.insert(name.into(),V::Text(v.clone()));
    }
    Ok(p)
}
fn graph_primitive(node:&str,p:BTreeMap<String,V>)->R<V>{
    let radial=node!="GeometryNodeMeshUVSphere";
    let mut outputs=BTreeMap::from([("Mesh".into(),port(Kind::Geometry,"Mesh")),("UV Map".into(),port(Kind::List,"UV Map")),("UV Map Domain".into(),port(Kind::Text,"UV Map Domain"))]);
    if radial{
        for mask in ["Top","Side","Bottom"]{
            outputs.insert(mask.into(),port(Kind::List,mask));
            let domain=format!("{mask} Domain");outputs.insert(domain.clone(),port(Kind::Text,&domain));
        }
    }
    let first=GraphNode{id:"primitive".into(),operation:Op::Catalog{bl_idname:node.into(),outputs},sockets:p.into_iter().map(|(k,v)|(k,literal(v))).collect()};
    let mut nodes=vec![first];let mut prev=wire("primitive","Mesh");
    let mut captures=vec![("UV Map".to_string(),"check_uv".to_string(),"FLOAT_VECTOR","CORNER")];
    if radial{
        for mask in ["Top","Side","Bottom"]{
            for d in ["POINT","FACE"]{captures.push((mask.into(),format!("check_{}_{}",mask.to_lowercase(),d.to_lowercase()),"BOOLEAN",d));}
        }
    }
    for (out,name,ty,domain) in captures{
        let prev_domain=format!("{out} Domain");
        let node=GraphNode{id:name.clone(),operation:Op::Catalog{bl_idname:"GeometryNodeStoreNamedAttribute".into(),outputs:BTreeMap::from([
            ("Geometry".into(),OutputPort{kind:Kind::Geometry,selector:None})
        ])},sockets:BTreeMap::from([
            ("Geometry".into(),Binding::Link(prev)),("Value".into(),Binding::Link(wire("primitive",&out))),
            ("Value Domain".into(),Binding::Link(wire("primitive",&prev_domain))),
            ("Name".into(),literal(V::Text(name.clone()))),("Data Type".into(),literal(V::Text(ty.into()))),
            ("Domain".into(),literal(V::Text(domain.into())))
        ])};
        nodes.push(node);prev=wire(&name,"Geometry");
    }
    let graph=Graph{inputs:BTreeMap::new(),nodes,outputs:BTreeMap::from([("Geometry".into(),prev)])};
    use serde::de::IntoDeserializer;
    let imported=Graph::import(serde_json::to_value(graph)?.into_deserializer())?;
    let mut evaluated=imported.evaluate(&BTreeMap::new())?;
    Ok(evaluated.remove("Geometry").ok_or("missing graph output")?)
}
fn shape(m:Mesh)->R<Value>{
    let mut attrs=BTreeMap::new();
    for a in &m.custom_attributes{
        let (ty,vals)=match &a.values{AttributeValues::Vec3(v)=>("FLOAT_VECTOR",json!(v)),AttributeValues::Bool(v)=>("BOOLEAN",json!(v)),_=>return Err("unexpected native radial capture type".into())};
        attrs.insert(a.name.clone(),json!({"domain":a.domain,"data_type":ty,"values":vals}));
    }
    Ok(json!({"verts":m.vertices,"edges":m.edges,"faces":m.faces.iter().map(|f|f.vertices.clone()).collect::<Vec<_>>(),
        "materials":m.faces.iter().map(|f|f.material_index).collect::<Vec<_>>(),"smooth":m.faces.iter().map(|f|f.smooth).collect::<Vec<_>>(),
        "face_normals":m.face_normals,"vertex_normals":m.vertex_normals,"attributes":attrs}))
}
fn main()->R<()>{
    let cases:Vec<Case>=serde_json::from_reader(std::io::stdin().lock())?;
    let mut out=BTreeMap::new();
    for c in cases{
        let result=graph_primitive(&c.node,parameters(&c)?);
        let row=match result{
            Ok(V::Geometry(m))=>match shape(m){Ok(v)=>v,Err(e)=>json!({"native_error":e.to_string()})},
            Ok(V::InvalidInput(s))=>json!({"invalid":s}),
            Ok(_)=>json!({"unexpected_type":true}),
            Err(e)=>json!({"native_error":e.to_string()})
        };
        out.insert(c.name,row);
    }
    println!("{}",serde_json::to_string(&out)?);Ok(())
}

