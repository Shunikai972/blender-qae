#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face,CustomAttribute,AttributeValues as A};
use aether_nodes::{eval_blender_node,CatalogValue as V};
use std::collections::BTreeMap;

fn mesh()->Mesh{
    let mut m=Mesh::new("source",vec![[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[2.,1.,0.]],vec![Face{vertices:vec![0,1,2],smooth:false,material_index:0}]);
    m.custom_attributes.push(CustomAttribute{name:"keep".into(),domain:"FACE".into(),values:A::Bool(vec![true])});
    m
}
fn ev(id:&str,m:Mesh,p:&[(&str,V)])->V{
    let mut s:BTreeMap<_,_>=p.iter().map(|(k,v)|(k.to_string(),v.clone())).collect();
    s.insert("Geometry".into(),V::Geometry(m));
    eval_blender_node(id,&s).expect("known node")
}
#[test]
fn face_only_deletion_retains_wire_and_point_data(){
    let m=mesh();let V::Geometry(o)=ev("GeometryNodeDeleteGeometry",m.clone(),&[("Domain",V::Text("FACE".into())),("Mode",V::Text("ONLY_FACE".into()))])else{panic!("no geometry")};
    assert_eq!(o.vertices,m.vertices);assert_eq!(o.edges,m.edges);assert!(o.faces.is_empty());
    assert!(o.custom_attributes.iter().any(|a|matches!(&a.values,A::Bool(v) if v.is_empty())));
}
#[test]
fn unselected_store_initializes_new_domain_and_overwrite_no_duplicate(){
    let m=mesh();let p=[("Domain",V::Text("EDGE".into())),("Name",V::Text("test".into())),("Data Type",V::Text("INT".into())),("Value",V::Int(16777221)),("Selection",V::Bool(false))];
    let V::Geometry(o)=ev("GeometryNodeStoreNamedAttribute",m,p.as_slice())else{panic!()};
    let a=o.custom_attributes.iter().find(|a|a.name=="test").unwrap();assert_eq!(a.domain,"EDGE");assert!(matches!(&a.values,A::Int(v)if v==&[0,0,0]));
    let mut q=p.to_vec();q[4].1=V::Bool(true);
    let V::Geometry(o)=ev("GeometryNodeStoreNamedAttribute",o,q.as_slice())else{panic!()};
    assert_eq!(o.custom_attributes.iter().filter(|a|a.name=="test").count(),1);
    assert!(matches!(&o.custom_attributes.iter().find(|a|a.name=="test").unwrap().values,A::Int(v)if v==&[16777221;3]));
}
#[test]
fn duplicate_budget_and_false_selection(){
    let m=mesh();
    let p=[("Domain",V::Text("POINT".into())),("Amount",V::Int(1_000_000))];
    assert!(matches!(ev("GeometryNodeDuplicateElements",m.clone(),&p),V::InvalidInput(_)));
    let p=[("Domain",V::Text("EDGE".into())),("Selection",V::Bool(false)),("Amount",V::Int(2))];
    let V::Geometry(o)=ev("GeometryNodeDuplicateElements",m,&p)else{panic!()};assert!(o.vertices.is_empty()&&o.edges.is_empty()&&o.faces.is_empty());
}
#[test]
fn reject_invalid_indices_and_malformed_domain(){
    let mut m=mesh();m.edges[0]=[0,100];
    assert!(matches!(ev("GeometryNodeSplitEdges",m,&[]),V::InvalidInput(_)));
    assert!(matches!(ev("GeometryNodeDeleteGeometry",mesh(),&[("Domain",V::Text("CORNER".into()))]),V::InvalidInput(_)));
}
#[test]
fn joins_wire_and_corner_attributes_into_shared_result(){
    let mut a=mesh();a.custom_attributes.push(CustomAttribute{name:"uvlike".into(),domain:"CORNER".into(),values:A::Vec3(vec![[0.25_f32,0.,0.];3])});
    let b=mesh();let p=BTreeMap::from([("Geometry".into(),V::Geometry(a)),("Geometry_1".into(),V::Geometry(b))]);
    let Some(V::Geometry(m))=eval_blender_node("GeometryNodeJoinGeometry",&p)else{panic!()};
    assert_eq!(m.vertices.len(),8);assert_eq!(m.edges.len(),6);assert_eq!(m.faces.len(),2);
    assert!(matches!(&m.custom_attributes.iter().find(|a|a.name=="uvlike").unwrap().values,A::Vec3(v) if v.len()==6 && v[0]==[0.25_f32,0.,0.] && v[5]==[0.;3]));
}

#[test]
fn graph_import_nested_repeat_and_cycle_rejection(){
    use aether_nodes::catalog_graph::Graph;
    let data=serde_json::json!({"inputs":{"Geometry":"Geometry"},"nodes":[
        {"id":"repeat","operation":{"op":"repeat","iterations":3,"graph":{
            "inputs":{"Geometry":"Geometry"},"nodes":[{"id":"move","operation":{"op":"catalog","bl_idname":"GeometryNodeSetPosition","outputs":{"Geometry":{"kind":"Geometry"}}},
                "sockets":{"Geometry":{"source":"link","value":{"port":"Geometry"}},"Offset":{"source":"literal","value":{"Vec3":[1.25,-2.,0.5]}}}}],
            "outputs":{"Geometry":{"node":"move","port":"Geometry"}}}},
            "sockets":{"Geometry":{"source":"link","value":{"port":"Geometry"}}}}
    ],"outputs":{"Geometry":{"node":"repeat","port":"Geometry"}}});
    let bytes=serde_json::to_vec(&data).unwrap();let mut decoder=serde_json::Deserializer::from_slice(&bytes);
    let g=Graph::import(&mut decoder).unwrap();decoder.end().unwrap();
    let m=mesh();let params=BTreeMap::from([("Geometry".into(),V::Geometry(m))]);let out=g.evaluate(&params).unwrap();
    let V::Geometry(m)=&out["Geometry"]else{panic!()};assert_eq!(m.vertices[0],[3.75,-6.,1.5]);
    let mut broken=data;broken["nodes"][0]["sockets"]["Geometry"]["value"]["node"]=serde_json::json!("repeat");
    let g:Graph=serde_json::from_value(broken).unwrap();assert!(g.evaluate(&params).is_err());
}
