use aether_nodes::{eval_blender_node,CatalogValue as V,ListElementKind as K,NodeTree,NodeKind};
use aether_geometry::{Mesh,AttributeValues};
use std::collections::BTreeMap;
type P=BTreeMap<String,V>;
fn eval(node:&str,p:P)->V{eval_blender_node(node,&p).expect("native primitive class")}
fn geom(node:&str,p:P)->Mesh{match eval(node,p){V::Geometry(m)=>m,v=>panic!("expected mesh {v:?}")}}
fn ivec<I:IntoIterator<Item=(&'static str,i64)>>(p:I)->P{p.into_iter().map(|(k,v)|(k.into(),V::Int(v))).collect()}
#[test]
fn line_defaults_and_end_resolution_are_native(){
    let a=geom("GeometryNodeMeshLine",P::new());assert_eq!(a.vertices.len(),10);assert_eq!(a.vertices[9],[0.,0.,9.]);assert_eq!(a.edges.len(),9);
    let b=geom("GeometryNodeMeshLine",BTreeMap::from([
        ("Mode".into(),V::Text("END_POINTS".into())),("Count Mode".into(),V::Text("RESOLUTION".into())),
        ("Start Location".into(),V::Vec3([0.,0.,0.])),("Offset".into(),V::Vec3([2.,0.,0.])),("Resolution".into(),V::Float(0.6))
    ]));
    assert_eq!(b.vertices.len(),4);assert!((b.vertices[3][0]-1.8).abs()<2e-7);
    assert_eq!(geom("GeometryNodeMeshLine",ivec([("Count",0)])).vertices.len(),0);
    assert_eq!(geom("GeometryNodeMeshLine",ivec([("Count",1)])).edges.len(),0);
}
#[test]
fn grid_uv_domain_and_degenerate_axes(){
    let mut p=ivec([("Vertices X",1),("Vertices Y",4)]);
    p.insert("Size X".into(),V::Float(5.));p.insert("Size Y".into(),V::Float(3.));
    let g=geom("GeometryNodeMeshGrid",p.clone());assert_eq!(g.vertices,vec![[0.,-1.5,0.],[0.,-0.5,0.],[0.,0.5,0.],[0.,1.5,0.]]);assert_eq!(g.edges.len(),3);
    p.insert("Output".into(),V::Text("UV Map".into()));
    assert!(matches!(eval("GeometryNodeMeshGrid",p),V::List{element:K::Vec3,values}if values.is_empty()));
    let mut p=ivec([("Vertices X",2),("Vertices Y",2)]);
    p.insert("Size X".into(),V::Float(0.));
    let g=geom("GeometryNodeMeshGrid",p.clone());assert_eq!(g.faces[0].vertices,[0,2,3,1]);
    p.insert("Output".into(),V::Text("UV Map".into()));
    assert!(matches!(eval("GeometryNodeMeshGrid",p),V::List{element:K::Vec3,values} if values.len()==4&&values.iter().all(|v|matches!(v,V::Vec3(x)if x[0]==0.))));
}
#[test]
fn cube_surface_and_uv_islands(){
    let c=geom("GeometryNodeMeshCube",ivec([("Vertices X",4),("Vertices Y",3),("Vertices Z",3)]));
    assert_eq!(c.vertices.len(),34);assert_eq!(c.faces.len(),32);assert_eq!(c.edges.len(),64);
    assert_eq!(c.vertices[0],[-0.5,-0.5,-0.5]);
    assert!(c.faces.iter().zip(&c.face_normals).all(|(f,n)|{
        let v=c.vertices[f.vertices[0]as usize];v.iter().zip(n).map(|(x,y)|x*y).sum::<f64>()>0.
    }));
    assert!(matches!(eval("GeometryNodeMeshCube",BTreeMap::from([("Output".into(),V::Text("UV Map".into()))])),
        V::List{element:K::Vec3,values} if values.len()==24&&matches!(values[0],V::Vec3([0.25,0.375,0.])))
    );
}
#[test]
fn cube_dimensional_collapse_and_legacy_size_aliases(){
    let c=geom("GeometryNodeMeshCube",ivec([("Vertices X",1),("Vertices Y",3),("Vertices Z",4)]));
    assert_eq!(c.vertices.len(),12);assert_eq!(c.faces.len(),6);
    assert!(c.vertices.iter().all(|v|v[0]==0.));
    assert!(c.face_normals.iter().all(|n|(n[0]-1.).abs()<1e-6));
    let c=geom("GeometryNodeMeshCube",BTreeMap::from([("SizeX".into(),V::Float(4.))]));
    assert_eq!(c.vertices[0][0],-2.);assert_eq!(c.vertices[7][0],2.);
    assert_eq!(geom("GeometryNodeMeshCube",ivec([("Vertices X",0)])).faces.len(),0);
}
#[test]
fn circle_outer_edges_and_real_fan_center(){
    let mut p=ivec([("Vertices",5)]);
    let a=geom("GeometryNodeMeshCircle",p.clone());assert_eq!(a.edges.len(),5);assert!(a.faces.is_empty());
    p.insert("Fill Type".into(),V::Text("TRIANGLE_FAN".into()));let b=geom("GeometryNodeMeshCircle",p.clone());
    assert_eq!((b.vertices.len(),b.edges.len(),b.faces.len()),(6,10,5));assert_eq!(b.vertices[5],[0.;3]);
    assert_eq!(b.faces[4].vertices,[4,0,5]);
    p.insert("Radius".into(),V::Float(0.));let z=geom("GeometryNodeMeshCircle",p);assert_eq!(z.faces.len(),5);
}
#[test]
fn explicit_uv_list_storage_checks_domain_length_and_type(){
    let g=geom("GeometryNodeMeshGrid",ivec([("Vertices X",2),("Vertices Y",2)]));
    let mut p=BTreeMap::from([("Geometry".into(),V::Geometry(g)),("Domain".into(),V::Text("CORNER".into())),("Name".into(),V::Text("uv".into())),
        ("Data Type".into(),V::Text("FLOAT_VECTOR".into())),("Value".into(),V::List{element:K::Vec3,values:vec![V::Vec3([0.5,0.25,0.]);4]})]);
    let c=geom("GeometryNodeStoreNamedAttribute",p.clone());assert!(c.custom_attributes.iter().any(|a|a.name=="uv"&&a.domain=="CORNER"&&matches!(&a.values,AttributeValues::Vec3(v)if v==&vec![[0.5,0.25,0.];4])));
    p.insert("Value".into(),V::List{element:K::Vec3,values:vec![]});assert!(matches!(eval("GeometryNodeStoreNamedAttribute",p.clone()),V::InvalidInput(_)));
    p.insert("Value".into(),V::List{element:K::Float,values:vec![V::Float(1.);4]});assert!(matches!(eval("GeometryNodeStoreNamedAttribute",p),V::InvalidInput(_)));
}
#[test]
fn primitive_budgets_and_invalid_parameters_do_not_forge_meshes(){
    assert!(matches!(eval("GeometryNodeMeshCube",ivec([("Vertices X",i32::MAX as i64),("Vertices Y",i32::MAX as i64),("Vertices Z",i32::MAX as i64)])),V::InvalidInput(_)));
    assert!(matches!(eval("GeometryNodeMeshLine",ivec([("Count",600001)])),V::InvalidInput(_)));
    assert!(matches!(eval("GeometryNodeMeshGrid",BTreeMap::from([("Size X".into(),V::Float(f64::MAX))])),V::InvalidInput(_)));
    assert!(matches!(eval("GeometryNodeMeshCircle",BTreeMap::from([("Fill Type".into(),V::Text("bad".into()))])),V::InvalidInput(_)));
}
#[test]
fn legacy_node_tree_serialized_subset_uses_shared_kernel(){
    for(kind,node,sockets)in [
        (NodeKind::MeshCube{size:[2.,1.,3.]},"GeometryNodeMeshCube",BTreeMap::from([("Size".into(),V::Vec3([2.,1.,3.]))])),
        (NodeKind::MeshGrid{size_x:2.,size_y:3.,vertices_x:1,vertices_y:3},"GeometryNodeMeshGrid",BTreeMap::from([("Size X".into(),V::Float(2.)),("Size Y".into(),V::Float(3.)),("Vertices X".into(),V::Int(1)),("Vertices Y".into(),V::Int(3))])),
        (NodeKind::MeshCircle{radius:1.5,vertices:5,fill:true},"GeometryNodeMeshCircle",BTreeMap::from([("Radius".into(),V::Float(1.5)),("Vertices".into(),V::Int(5)),("Fill Type".into(),V::Text("NGON".into()))])),
        (NodeKind::MeshLine{count:1,step:[1.,2.,3.]},"GeometryNodeMeshLine",BTreeMap::from([("Count".into(),V::Int(1)),("Offset".into(),V::Vec3([1.,2.,3.]))]))
    ]{
        let mut tree=NodeTree::new("legacy","GeometryNodeTree");
        tree.add_node("primitive","Legacy primitive",kind);tree.add_node("out","Output",NodeKind::GroupOutput);tree.link("primitive","Mesh","out","Geometry");
        let tree:NodeTree=serde_json::from_slice(&serde_json::to_vec(&tree).unwrap()).unwrap();
        let a=tree.evaluate_geometry().unwrap().unwrap();let b=geom(node,sockets);
        assert_eq!(a.vertices,b.vertices);assert_eq!(a.edges,b.edges);assert_eq!(a.faces.iter().map(|f|&f.vertices).collect::<Vec<_>>(),b.faces.iter().map(|f|&f.vertices).collect::<Vec<_>>());
    }
}

