#![forbid(unsafe_code)]
use aether_nodes::{eval_blender_node,CatalogValue as V,ListElementKind as K};
use aether_geometry::{Mesh,Face,CustomAttribute,AttributeValues as A,UvLayer,ShapeKey};
use std::collections::BTreeMap;
fn ev(m:Mesh,p:impl IntoIterator<Item=(&'static str,V)>)->V{
    let mut p=p.into_iter().map(|(k,v)|(k.to_owned(),v)).collect::<BTreeMap<_,_>>();
    p.insert("Mesh".into(),V::Geometry(m));
    eval_blender_node("GeometryNodeExtrudeMesh",&p).unwrap()
}
fn get(v:V)->Mesh{match v{V::Geometry(m)=>m,x=>panic!("expected mesh {x:?}")}}
fn face(v:Vec<u32>,mat:u32,smooth:bool)->Face{Face{vertices:v,material_index:mat,smooth}}
fn attr(name:&str,domain:&str,v:A)->CustomAttribute{CustomAttribute{name:name.into(),domain:domain.into(),values:v}}
fn mesh()->Mesh{
    let mut m=Mesh::new("two",vec![[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.],[2.,0.,0.],[3.,0.,0.]],vec![face(vec![0,1,2],0,false),face(vec![0,2,3],1,true)]);
    m.edges=vec![[0,1],[1,2],[2,0],[2,3],[3,0],[4,5]];
    m.material_slots=vec!["A".into(),"B".into()];
    m.custom_attributes.push(attr("p","POINT",A::Int(vec![1,2,3,4,5,6])));
    m.custom_attributes.push(attr("b","EDGE",A::Bool(vec![true,false,false,false,false,false])));
    m.custom_attributes.push(attr("e","EDGE",A::Float(vec![1.,2.,3.,4.,5.,6.])));
    m.custom_attributes.push(attr("f","FACE",A::Int(vec![3,4])));
    m.custom_attributes.push(attr("c","CORNER",A::Int(vec![10,11,12,20,21,22])));
    m.uv_layers.push(UvLayer{name:"UV".into(),face_corner_uvs:vec![vec![[0.,0.],[1.,0.],[1.,1.]],vec![[0.,0.],[1.,1.],[0.,1.]]]});
    m
}
fn bool_mask(v:V)->Vec<bool>{let V::List{element:K::Bool,values}=v else{panic!("expected mask")};values.into_iter().map(|v|match v{V::Bool(b)=>b,_=>panic!("bad mask")}).collect()}
fn mask_param(v:&[bool])->V{V::List{element:K::Bool,values:v.iter().map(|&b|V::Bool(b)).collect()}}
#[test]
fn vertex_extrude_propagates_point_edge_data_and_exposes_domains(){
    let m=mesh();
    let p=[("Mode",V::Text("VERTICES".into())),("Selection",mask_param(&[true,false,false,false,true,false])),("Offset",V::Vec3([0.,0.,2.])),("Offset Scale",V::Float(0.5)),("Top Attribute",V::Text("top".into())),("Side Attribute",V::Text("side".into()))];
    let out=get(ev(m.clone(),p.clone()));
    assert_eq!((out.vertices.len(),out.edges.len(),out.faces.len()),(8,8,2));assert_eq!(out.vertices[6],[0.,0.,1.]);assert_eq!(out.vertices[7],[2.,0.,1.]);
    assert!(matches!(&out.custom_attributes[0].values,A::Int(x)if x==&[1,2,3,4,5,6,1,5]));
    assert!(matches!(&out.custom_attributes[1].values,A::Bool(x)if x[6]&&!x[7])); // OR not majority
    let mut top=p.to_vec();top.push(("Output",V::Text("Top".into())));
    assert_eq!(bool_mask(ev(m.clone(),top)),vec![false,false,false,false,false,false,true,true]);
    let mut side=p.to_vec();side.push(("Output",V::Text("Side Domain".into())));
    assert!(matches!(ev(m,side),V::Text(s)if s=="EDGE"));
}
#[test]
fn edge_side_faces_have_real_provenance_and_default_for_loose_edge(){
    let m=mesh();let out=get(ev(m,[
        ("Mode",V::Text("EDGES".into())),("Selection",mask_param(&[false,false,true,false,false,true])),
        ("Offset",V::Vec3([0.,0.,1.])),("Top Attribute",V::Text("top".into())),("Side Attribute",V::Text("side".into()))
    ]));
    assert_eq!((out.vertices.len(),out.edges.len(),out.faces.len()),(10,12,4));
    assert_eq!(out.faces[2].material_index,1);assert!(!out.faces[2].smooth);
    assert_eq!(out.faces[3].material_index,0);assert!(out.faces[3].smooth);
    assert!(matches!(&out.custom_attributes[3].values,A::Int(v)if v==&[3,4,4,0]));
    assert!(matches!(&out.custom_attributes[4].values,A::Int(v)if v[v.len()-4..]==[0,0,0,0]));
    let top=out.custom_attributes.iter().find(|a|a.name=="top").unwrap();assert_eq!(top.domain,"EDGE");
    let side=out.custom_attributes.iter().find(|a|a.name=="side").unwrap();assert!(matches!(&side.values,A::Bool(v)if v==&[false,false,true,true]));
}
#[test]
fn face_individual_and_region_have_distinct_topology(){
    let m=mesh();let a=get(ev(m.clone(),[("Mode",V::Text("FACES".into())),("Individual",V::Bool(true)),("Offset",V::Vec3([0.,0.,1.]))]));
    let b=get(ev(m,[("Mode",V::Text("FACES".into())),("Individual",V::Bool(false)),("Offset",V::Vec3([0.,0.,1.]))]));
    assert_eq!((a.vertices.len(),a.edges.len(),a.faces.len()),(12,18,8));
    assert_eq!((b.vertices.len(),b.edges.len(),b.faces.len()),(10,14,6));
    assert_eq!(a.faces[0].vertices,vec![6,7,8]);
    assert_eq!(a.faces[2].vertices,vec![7,6,0,1]);
    assert_eq!(a.uv_layers[0].face_corner_uvs[2],vec![[1.,0.],[0.,0.],[0.,0.],[1.,0.]]);
}
#[test]
fn closed_region_moves_existing_vertices_without_fake_side_faces(){
    let m=Mesh::create_box("box",[2.;3]);
    let p=[("Mode",V::Text("FACES".into())),("Individual",V::Bool(false)),("Offset",V::Vec3([0.25,0.5,1.]))];
    let out=get(ev(m.clone(),p.clone()));
    assert_eq!((out.vertices.len(),out.edges.len(),out.faces.len()),(m.vertices.len(),m.edges.len(),m.faces.len()));
    for(a,b)in out.vertices.iter().zip(&m.vertices){assert_eq!(*a,[b[0]+0.25,b[1]+0.5,b[2]+1.]);}
    let mut mask=p.to_vec();mask.push(("Output",V::Text("Side".into())));
    assert!(bool_mask(ev(m,mask)).iter().all(|&b|!b));
}
#[test]
fn no_selection_and_invalid_metadata_are_not_fake_success(){
    let m=mesh();let unchanged=get(ev(m.clone(),[("Selection",V::Bool(false)),("Offset",V::Vec3([0.,0.,1.]))]));
    assert_eq!(unchanged.vertices,m.vertices);assert_eq!(unchanged.faces.len(),m.faces.len());
    assert!(matches!(ev(m.clone(),[("Top Attribute",V::Text("Side".into())),("Side Attribute",V::Text("Side".into()))]),V::InvalidInput(_)));
    assert!(matches!(ev(m.clone(),[("Mode",V::Text("BAD".into()))]),V::InvalidInput(_)));
    let mut m=m;m.shape_keys.push(ShapeKey{name:"active".into(),value:1.,offsets:vec![[0.;3];m.vertices.len()]});
    assert!(matches!(ev(m,[("Selection",V::Bool(true))]),V::InvalidInput(s)if s.contains("shape keys")));
}
#[test]
fn top_mask_can_feed_downstream_real_selection(){
    let m=mesh();let p=[("Mode",V::Text("VERTICES".into())),("Selection",mask_param(&[true,false,false,false,false,false])),("Offset",V::Vec3([0.,0.,1.]))];
    let out=get(ev(m.clone(),p.clone()));let mut top=p.to_vec();top.push(("Output",V::Text("Top".into())));
    let top=ev(m,top);
    let params=BTreeMap::from([("Geometry".into(),V::Geometry(out)),("Selection".into(),top),("Offset".into(),V::Vec3([0.5,0.,0.]))]);
    let moved=get(eval_blender_node("GeometryNodeSetPosition",&params).unwrap());
    assert_eq!(moved.vertices[0],[0.,0.,0.]);assert_eq!(moved.vertices[6],[0.5,0.,1.]);
}

