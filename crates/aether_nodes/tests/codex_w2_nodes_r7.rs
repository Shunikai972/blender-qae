#![forbid(unsafe_code)]
use aether_nodes::{eval_blender_node,CatalogValue as V,ListElementKind as K,MenuItem};
use aether_geometry::{Mesh,Face,CustomAttribute,AttributeValues as A,UvLayer};
use std::collections::BTreeMap;
fn ev(n:&str,m:Mesh,s:impl IntoIterator<Item=(&'static str,V)>)->V{
    let mut p=s.into_iter().map(|(k,v)|(k.to_owned(),v)).collect::<BTreeMap<_,_>>();
    p.insert(if n=="GeometryNodeFlipFaces"{"Mesh".into()}else{"Geometry".into()},V::Geometry(m));
    eval_blender_node(n,&p).unwrap()
}
fn get(v:V)->Mesh{match v{V::Geometry(m)=>m,x=>panic!("expected mesh {x:?}")}}
fn face(v:Vec<u32>)->Face{Face{vertices:v,material_index:0,smooth:true}}
fn attr(name:&str,domain:&str,v:A)->CustomAttribute{CustomAttribute{name:name.into(),domain:domain.into(),values:v}}
fn close(a:f64,b:f64){assert!((a-b).abs()<2e-6,"{a} != {b}");}
fn triangle()->Mesh{
    let mut m=Mesh::new("triangle",vec![[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]],vec![face(vec![0,1,2])]);
    m.custom_attributes.push(attr("selected","POINT",A::Bool(vec![true,false,true])));
    m.custom_attributes.push(attr("move","POINT",A::Vec3(vec![[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]])));
    m.custom_attributes.push(attr("corners","CORNER",A::Int(vec![1,2,3])));
    m.uv_layers.push(UvLayer{name:"UV".into(),face_corner_uvs:vec![vec![[0.,0.],[1.,0.],[0.,1.]]]});m
}
#[test]
fn explicit_position_and_offset_evaluate_original_geometry_mask(){
    let m=triangle();
    let out=get(ev("GeometryNodeSetPosition",m.clone(),[
        ("Selection",V::Text("selected".into())),("Position",V::Vec3([2.,3.,4.])),("Offset",V::Text("move".into()))]));
    assert_eq!(out.vertices,vec![[3.,3.,4.],[1.,0.,0.],[2.,3.,5.]]);
    assert_eq!(out.faces[0].vertices,m.faces[0].vertices);
    assert_eq!(out.uv_layers[0].face_corner_uvs,m.uv_layers[0].face_corner_uvs);
    assert!(matches!(ev("GeometryNodeSetPosition",m,[("Selection",V::List{element:K::Int,values:vec![V::Int(1);3]})]),V::InvalidInput(_)));
}
#[test]
fn transform_matrix_is_affine_and_menu_schema_is_checked(){
    let m=triangle();
    let menu=V::Menu{selected:1,items:vec![MenuItem{id:0,name:"Components".into()},MenuItem{id:1,name:"Matrix".into()}]};
    let mat=[-2.,0.,0.,1.,0.,1.,0.,2.,0.,0.,1.5,-1.,0.5,-0.25,0.,2.];
    let out=get(ev("GeometryNodeTransform",m.clone(),[("Mode",menu),("Transform",V::Matrix4(mat))]));
    assert_eq!(out.vertices,vec![[1.,2.,-1.],[-1.,2.,-1.],[1.,3.,-1.]]);
    assert_eq!(out.faces[0].vertices,m.faces[0].vertices);
    assert_eq!(out.face_normals[0],[0.,0.,-1.]);
    let invalid=V::Menu{selected:1,items:vec![MenuItem{id:0,name:"All".into()},MenuItem{id:1,name:"Connected".into()}]};
    assert!(matches!(ev("GeometryNodeTransform",m,[("Mode",invalid)]),V::InvalidInput(_)));
}
#[test]
fn selective_flip_keeps_first_corner_and_preserves_uv_attributes(){
    let m=triangle();let out=get(ev("GeometryNodeFlipFaces",m.clone(),[("Selection",V::Bool(true))]));
    assert_eq!(out.faces[0].vertices,vec![0,2,1]);
    assert_eq!(out.uv_layers[0].face_corner_uvs[0],vec![[0.,0.],[0.,1.],[1.,0.]]);
    assert!(matches!(&out.custom_attributes[2].values,A::Int(x)if x==&[1,3,2]));
    assert_eq!(get(ev("GeometryNodeFlipFaces",m.clone(),[("Selection",V::Text("selected".into()))])).faces[0].vertices,m.faces[0].vertices);
}
#[test]
fn connected_cluster_centroid_differs_from_greedy_seed(){
    let mut m=Mesh::new("chain",vec![[0.,0.,0.],[0.05,0.,0.],[0.1,0.,0.],[1.,0.,0.]],vec![]);
    m.edges=vec![[0,1],[1,2],[2,3]];
    m.custom_attributes.push(attr("exact","POINT",A::Int(vec![16777221,16777223,16777225,-2])));
    m.custom_attributes.push(attr("mask","POINT",A::Bool(vec![true,false,true,false])));
    let a=get(ev("GeometryNodeMergeByDistance",m.clone(),[("Distance",V::Float(0.08)),("Mode",V::Text("All".into()))]));
    let b=get(ev("GeometryNodeMergeByDistance",m,[("Distance",V::Float(0.08)),("Mode",V::Text("Connected".into()))]));
    assert_eq!(a.vertices.len(),3);assert_eq!(b.vertices.len(),2);
    close(a.vertices[0][0],0.025);close(b.vertices[0][0],0.05);
    assert!(matches!(&a.custom_attributes[0].values,A::Int(v)if v==&[16777222,16777225,-2]));
    assert!(matches!(&b.custom_attributes[0].values,A::Int(v)if v==&[16777223,-2]));
    assert!(matches!(&a.custom_attributes[1].values,A::Bool(v)if v==&[true,true,false]));
}
#[test]
fn collapsed_corner_and_edge_provenance_mixes_exactly(){
    let mut m=Mesh::new("quad",vec![[0.,0.,0.],[0.03125,0.,0.],[1.,1.,0.],[0.,1.,0.]],vec![face(vec![0,1,2,3])]);
    m.edges=vec![[0,1],[1,2],[2,3],[3,0]];
    m.uv_layers.push(UvLayer{name:"UV".into(),face_corner_uvs:vec![vec![[0.,0.],[0.5,0.],[1.,1.],[0.,1.]]]});
    m.custom_attributes.push(attr("corner","CORNER",A::Int(vec![1,4,7,10])));
    m.custom_attributes.push(attr("edge","EDGE",A::Float(vec![1.,4.,7.,10.])));
    let out=get(ev("GeometryNodeMergeByDistance",m,[("Distance",V::Float(0.125)),("Mode",V::Text("Connected".into()))]));
    assert_eq!(out.faces[0].vertices,vec![0,1,2]);
    assert_eq!(out.uv_layers[0].face_corner_uvs[0][0],[0.25,0.]);
    assert!(matches!(&out.custom_attributes[0].values,A::Int(v)if v==&[3,7,10]));
    let A::Float(v)=&out.custom_attributes[1].values else{panic!()};
    let map=out.edges.iter().zip(v).map(|(&[a,b],&v)|([a.min(b),a.max(b)],v)).collect::<BTreeMap<_,_>>();
    assert_eq!(map[&[0,1]],4.);assert_eq!(map[&[0,2]],10.);assert_eq!(map[&[1,2]],7.);
}
#[test]
fn merge_nonconsecutive_polygon_split_is_explicit_and_zero_modes_differ(){
    let mut m=Mesh::new("coincident",vec![[0.,0.,0.],[0.,0.,0.]],vec![]);m.edges=vec![[0,1]];
    let a=get(ev("GeometryNodeMergeByDistance",m.clone(),[("Distance",V::Float(0.)),("Mode",V::Text("All".into()))]));
    let b=get(ev("GeometryNodeMergeByDistance",m,[("Distance",V::Float(0.)),("Mode",V::Text("Connected".into()))]));
    assert_eq!(a.vertices.len(),2);assert_eq!(b.vertices.len(),1);
    let mut face_split=Mesh::new("concave",vec![[0.,0.,0.],[1.,0.,0.],[0.01,0.02,0.],[0.,1.,0.]],vec![face(vec![0,1,2,3])]);
    face_split.edges=vec![[0,1],[1,2],[2,3],[3,0]];
    assert!(matches!(ev("GeometryNodeMergeByDistance",face_split,[("Distance",V::Float(0.1)),("Mode",V::Text("All".into()))]),V::InvalidInput(s)if s.contains("nonconsecutive")));
}

