#![forbid(unsafe_code)]
use aether_nodes::{eval_blender_node,CatalogValue as V};
use aether_nodes::catalog_graph::{Graph,GraphNode,Op,Kind,OutputPort,Binding,Wire};
use aether_geometry::{Mesh,AttributeValues};
use serde::Deserialize;
use serde_json::{json,Value};
use std::collections::BTreeMap;
type R<T>=Result<T,Box<dyn std::error::Error>>;
#[derive(Deserialize)]
struct Case{name:String,node:String,properties:BTreeMap<String,String>,uv:bool,sockets:BTreeMap<String,V>}
fn wire(node:&str,port:&str)->Wire{Wire{node:Some(node.into()),port:port.into()}}
fn literal(v:V)->Binding{Binding::Literal(v)}
fn port(kind:Kind,selector:&str)->OutputPort{OutputPort{kind,selector:Some(selector.into())}}
fn parameters(c:&Case)->R<BTreeMap<String,V>>{
    let mut p=c.sockets.clone();
    for(k,v)in &c.properties{
        let name=match k.as_str(){"mode"=>"Mode","count_mode"=>"Count Mode","fill_type"=>"Fill Type",_=>return Err("unknown fixture RNA property".into())};
        p.insert(name.into(),V::Text(v.clone()));
    }
    Ok(p)
}
fn graph_primitive(node:&str,p:BTreeMap<String,V>)->R<(V,String)>{
    let first=GraphNode{id:"primitive".into(),operation:Op::Catalog{bl_idname:node.into(),outputs:BTreeMap::from([
        ("Mesh".into(),port(Kind::Geometry,"Mesh")),("UV Map".into(),port(Kind::List,"UV Map")),("UV Domain".into(),port(Kind::Text,"UV Map Domain"))
    ])},sockets:p.into_iter().map(|(k,v)|(k,literal(v))).collect()};
    let second=GraphNode{id:"capture_uv".into(),operation:Op::Catalog{bl_idname:"GeometryNodeStoreNamedAttribute".into(),outputs:BTreeMap::from([
        ("Geometry".into(),OutputPort{kind:Kind::Geometry,selector:None})
    ])},sockets:BTreeMap::from([
        ("Geometry".into(),Binding::Link(wire("primitive","Mesh"))),("Value".into(),Binding::Link(wire("primitive","UV Map"))),
        ("Name".into(),literal(V::Text("check_uv".into()))),("Data Type".into(),literal(V::Text("FLOAT_VECTOR".into()))),
        ("Domain".into(),literal(V::Text("CORNER".into())))
    ])};
    let graph=Graph{inputs:BTreeMap::new(),nodes:vec![first,second],outputs:BTreeMap::from([
        ("Geometry".into(),wire("capture_uv","Geometry")),("Domain".into(),wire("primitive","UV Domain"))
    ])};
    use serde::de::IntoDeserializer;
    let imported=Graph::import(serde_json::to_value(graph)?.into_deserializer())?;
    let mut evaluated=imported.evaluate(&BTreeMap::new())?;
    let Some(V::Text(domain))=evaluated.remove("Domain")else{return Err("missing UV domain output".into());};
    Ok((evaluated.remove("Geometry").ok_or("missing graph output")?,domain))
}
fn shape(m:Mesh,domain:&str)->R<Value>{
    let attr=m.custom_attributes.iter().find(|a|a.name=="check_uv");
    let (udata,values)=if let Some(a)=attr{
        if a.domain!=domain{return Err("native capture domain contradicts source field domain".into());}
        let AttributeValues::Vec3(v)=&a.values else{return Err("native UV capture is not vector".into());};
        (Some(a.domain.clone()),v.clone())
    }else{
        if domain!="NONE"{return Err("missing UV capture".into());}
        (None,vec![])
    };
    Ok(json!({"verts":m.vertices,"edges":m.edges,"faces":m.faces.iter().map(|f|f.vertices.clone()).collect::<Vec<_>>(),
        "uv_domain":udata,"uvs":values,"materials":m.faces.iter().map(|f|f.material_index).collect::<Vec<_>>(),
        "smooth":m.faces.iter().map(|f|f.smooth).collect::<Vec<_>>(),"face_normals":m.face_normals}))
}
fn main()->R<()>{
    let cases:Vec<Case>=serde_json::from_reader(std::io::stdin().lock())?;
    let mut out=BTreeMap::new();
    for c in cases{
        let p=parameters(&c)?;
        let result=if c.uv{graph_primitive(&c.node,p)}else{
            eval_blender_node(&c.node,&p).map(|v|(v,"NONE".to_string())).ok_or_else(||"primitive route absent".into())
        };
        let row=match result{
            Ok((V::Geometry(m),domain))=>match shape(m,&domain){Ok(v)=>v,Err(e)=>json!({"native_error":e.to_string()})},
            Ok((V::InvalidInput(s),_))=>json!({"invalid":s}),
            Ok(_)=>json!({"unexpected_type":true}),
            Err(e)=>json!({"native_error":e.to_string()})
        };
        out.insert(c.name,row);
    }
    println!("{}",serde_json::to_string(&out)?);Ok(())
}

