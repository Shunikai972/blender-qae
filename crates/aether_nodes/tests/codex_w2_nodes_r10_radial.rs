use aether_nodes::{eval_blender_node,CatalogValue as V,ListElementKind as K,NodeTree,NodeKind};
use aether_geometry::{Mesh,AttributeValues};
use std::collections::BTreeMap;
type P=BTreeMap<String,V>;
fn eval(n:&str,p:P)->V{eval_blender_node(n,&p).expect("native radial class")}
fn geom(n:&str,p:P)->Mesh{match eval(n,p){V::Geometry(m)=>m,x=>panic!("radial geometry expected: {x:?}")}}
fn ints<I:IntoIterator<Item=(&'static str,i64)>>(p:I)->P{p.into_iter().map(|(k,v)|(k.into(),V::Int(v))).collect()}
fn read_mask(n:&str,p:&P,output:&str)->Vec<bool>{let mut p=p.clone();p.insert("Output".into(),V::Text(output.into()));match eval(n,p){V::List{element:K::Bool,values}=>values.into_iter().map(|x|match x{V::Bool(y)=>y,_=>panic!("mask element")}).collect(),v=>panic!("{v:?}")}}
fn domain(n:&str,p:&P,output:&str)->String{let mut p=p.clone();p.insert("Output".into(),V::Text(output.into()));match eval(n,p){V::Text(s)=>s,_=>panic!("domain output")}}
#[test]
fn uv_sphere_has_real_resolution_phase_flat_faces_and_corner_uv(){
    let mut p=ints([("Segments",5),("Rings",3)]);
    let m=geom("GeometryNodeMeshUVSphere",p.clone());assert_eq!((m.vertices.len(),m.edges.len(),m.faces.len()),(12,25,15));
    assert!(m.faces.iter().all(|f|!f.smooth));
    assert_eq!(m.faces[0].vertices,[0,1,2]);
    assert!(m.vertices[1][0]>0.&&m.vertices[1][1]>0.);assert_eq!(m.faces[10].vertices,[11,7,6]);
    p.insert("Output".into(),V::Text("UV Map".into()));assert!(matches!(eval("GeometryNodeMeshUVSphere",p),V::List{element:K::Vec3,values} if values.len()==50));
}
#[test]
fn uv_sphere_zero_radius_retains_analytic_vertex_normals(){
    let mut p=ints([("Segments",5),("Rings",3)]);p.insert("Radius".into(),V::Float(0.));
    let m=geom("GeometryNodeMeshUVSphere",p);assert!(m.vertices.iter().all(|v|*v==[0.;3]));
    assert_eq!(m.vertex_normals[0],[0.,0.,1.]);assert_eq!(m.vertex_normals.last().unwrap(),&[0.,0.,-1.]);
    assert!(m.vertex_normals.iter().all(|v|(v.iter().map(|x|x*x).sum::<f64>()-1.).abs()<1e-6));
}
#[test]
fn cylinder_real_fill_segments_and_qualified_source_domains(){
    let mut p=ints([("Vertices",5),("Side Segments",2),("Fill Segments",2)]);
    let m=geom("GeometryNodeMeshCylinder",p.clone());assert_eq!((m.vertices.len(),m.edges.len(),m.faces.len()),(25,45,22));
    assert_eq!(domain("GeometryNodeMeshCylinder",&p,"Top Domain"),"FACE");
    assert_eq!(read_mask("GeometryNodeMeshCylinder",&p,"Top").iter().filter(|&&b|b).count(),6);
    assert_eq!(read_mask("GeometryNodeMeshCylinder",&p,"Side").iter().filter(|&&b|b).count(),10);
    p.insert("Fill Type".into(),V::Text("NONE".into()));let m=geom("GeometryNodeMeshCylinder",p.clone());
    assert_eq!((m.vertices.len(),m.edges.len(),m.faces.len()),(15,25,10));
    assert_eq!(domain("GeometryNodeMeshCylinder",&p,"Top Domain"),"POINT");
    assert_eq!(read_mask("GeometryNodeMeshCylinder",&p,"Top").iter().filter(|&&b|b).count(),5);
}
#[test]
fn cone_default_tip_and_reverse_tip_distinct_from_cylinder(){
    let mut p=ints([("Vertices",8)]);
    let m=geom("GeometryNodeMeshCone",p.clone());assert_eq!((m.vertices.len(),m.edges.len(),m.faces.len()),(9,16,9));
    assert_eq!(m.vertices[0],[0.,0.,2.]);
    assert!(m.vertices[1..].iter().all(|p|p[2]==0.));
    assert_eq!(domain("GeometryNodeMeshCone",&p,"Top Domain"),"POINT");
    assert_eq!(read_mask("GeometryNodeMeshCone",&p,"Top").iter().filter(|&&b|b).count(),1);
    p.insert("Radius Bottom".into(),V::Float(0.));p.insert("Radius Top".into(),V::Float(1.));
    assert_eq!(domain("GeometryNodeMeshCone",&p,"Bottom Domain"),"POINT");
    let q=geom("GeometryNodeMeshCone",p);assert_eq!(q.vertices.last().unwrap(),&[0.,0.,0.]);
}
#[test]
fn zero_radius_line_has_absent_selection_not_fake_top_point(){
    let mut p=ints([("Vertices",5),("Side Segments",3)]);p.insert("Radius".into(),V::Float(0.));
    let m=geom("GeometryNodeMeshCylinder",p.clone());assert_eq!((m.vertices.len(),m.edges.len(),m.faces.len()),(4,3,0));
    assert_eq!(domain("GeometryNodeMeshCylinder",&p,"Top Domain"),"NONE");assert!(read_mask("GeometryNodeMeshCylinder",&p,"Top").is_empty());
    assert_eq!(m.vertex_normals[0],[0.,0.,1.]);assert_eq!(m.vertex_normals[3],[0.,0.,-1.]);
}
#[test]
fn explicit_field_list_adapts_real_point_face_incidence(){
    let p=ints([("Vertices",5)]);let m=geom("GeometryNodeMeshCone",p.clone());
    let mut q=BTreeMap::from([("Geometry".into(),V::Geometry(m)),("Name".into(),V::Text("cap".into())),("Domain".into(),V::Text("POINT".into())),("Data Type".into(),V::Text("BOOLEAN".into())),("Value Domain".into(),V::Text("FACE".into())),("Value".into(),V::List{element:K::Bool,values:read_mask("GeometryNodeMeshCone",&p,"Bottom").into_iter().map(V::Bool).collect()})]);
    let v=geom("GeometryNodeStoreNamedAttribute",q.clone());
    assert!(v.custom_attributes.iter().any(|a|a.name=="cap"&&a.domain=="POINT"&&matches!(&a.values,AttributeValues::Bool(v)if v==&vec![false,true,true,true,true,true])));
    q.insert("Value Domain".into(),V::Text("NONE".into()));assert!(matches!(eval("GeometryNodeStoreNamedAttribute",q),V::InvalidInput(_)));
}
#[test]
fn invalid_counts_and_unsafe_budgets_are_distinct(){
    assert!(geom("GeometryNodeMeshUVSphere",ints([("Segments",2)])).vertices.is_empty());
    assert!(geom("GeometryNodeMeshCylinder",ints([("Side Segments",0)])).vertices.is_empty());
    assert!(matches!(eval("GeometryNodeMeshCone",ints([("Vertices",i32::MAX as i64),("Side Segments",i32::MAX as i64),("Fill Segments",i32::MAX as i64)])),V::InvalidInput(_)));
}
#[test]
fn legacy_uv_sphere_node_tree_serde_uses_same_actual_kernel(){
    let mut tree=NodeTree::new("legacy","GeometryNodeTree");
    tree.add_node("sphere","Sphere",NodeKind::MeshUvSphere{radius:1.25,segments:5,rings:3});tree.add_node("out","Output",NodeKind::GroupOutput);tree.link("sphere","Mesh","out","Geometry");
    let tree:NodeTree=serde_json::from_slice(&serde_json::to_vec(&tree).unwrap()).unwrap();
    let a=tree.evaluate_geometry().unwrap().unwrap();
    let b=geom("GeometryNodeMeshUVSphere",BTreeMap::from([("Radius".into(),V::Float(1.25)),("Segments".into(),V::Int(5)),("Rings".into(),V::Int(3))]));
    assert_eq!(a.vertices,b.vertices);assert_eq!(a.edges,b.edges);assert_eq!(a.vertex_normals,b.vertex_normals);
}


#[test]
fn flat_cone_keeps_blender_angle_weighted_cancellation() {
    let mut p = ints([("Vertices", 5), ("Side Segments", 2), ("Fill Segments", 2)]);
    p.insert("Depth".into(), V::Float(0.0));
    p.insert("Radius Top".into(), V::Float(0.0));
    p.insert("Radius Bottom".into(), V::Float(1.0));
    let mesh = geom("GeometryNodeMeshCone", p);
    let z: Vec<_> = mesh.vertex_normals.iter().map(|n| n[2]).collect();
    assert_eq!(z, [1.,1.,1.,1.,1.,1.,-1.,1.,1.,-1.,1.,-1.,-1.,-1.,-1.,-1.]);
}
