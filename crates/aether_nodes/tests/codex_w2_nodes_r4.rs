#![forbid(unsafe_code)]
use aether_nodes::{eval_blender_node,CatalogValue as V,ListElementKind as K};
use aether_geometry::{Mesh,Face};
use std::collections::BTreeMap;
fn ev(id:&str,x:&[(&str,V)])->V{eval_blender_node(id,&x.iter().map(|(k,v)|(k.to_string(),v.clone())).collect::<BTreeMap<_,_>>()).expect("routed node")}
#[test]
fn old_json_compat_and_typed_empty_list_roundtrip(){
    for json in [r#"{"Int":-123}"#,r#"{"Text":"abc"}"#,r#"{"Vec3":[1.0,2.0,3.0]}"#,r#"{"Bundle":{"a":"x"}}"#]{
        let value:V=serde_json::from_str(json).unwrap();assert_eq!(serde_json::to_value(value).unwrap(),serde_json::from_str::<serde_json::Value>(json).unwrap());
    }
    let empty=V::List{element:K::Text,values:Vec::new()};
    let raw=serde_json::to_vec(&empty).unwrap();let restored:V=serde_json::from_slice(&raw).unwrap();
    assert!(matches!(restored,V::List{element:K::Text,values}if values.is_empty()));
    let list=ev("FunctionNodeSplitString",&[("String",V::Text("|x||".into())),("Separator",V::Text("|".into()))]);
    let V::List{element:K::Text,values}=list else{panic!()};assert_eq!(values.len(),4);assert!(matches!(&values[0],V::Text(s)if s.is_empty()));assert!(matches!(&values[3],V::Text(s)if s.is_empty()));
}
#[test]
fn malformed_lists_and_budget_fail_closed(){
    let wrong=V::List{element:K::Int,values:vec![V::Text("bad".into())]};
    assert!(matches!(ev("GeometryNodeListLength",&[("List",wrong)]),V::InvalidInput(_)));
    let nested=V::List{element:K::Text,values:vec![V::List{element:K::Text,values:Vec::new()}]};
    assert!(matches!(ev("GeometryNodeListLength",&[("List",nested)]),V::InvalidInput(_)));
    let list=V::List{element:K::Bool,values:vec![]};
    assert!(matches!(ev("GeometryNodeListGetItem",&[("List",list),("Index",V::Int(0))]),V::InvalidInput(_)));
    assert!(matches!(ev("GeometryNodeFieldToList",&[("Count",V::Int(100_001)),("Field",V::Text("Index".into()))]),V::InvalidInput(_)));
}
#[test]
fn invalid_operation_and_int32_input_rejected(){
    for(id,p)in [("FunctionNodeIntegerMath",vec![("Operation",V::Text("MADEUP".into()))]),
        ("FunctionNodeIntegerMath",vec![("Value",V::Int(i64::MAX))]),("FunctionNodeBitMath",vec![("Shift",V::Int(i64::MAX))]),
        ("FunctionNodeFloatToInt",vec![("Float",V::Float(f64::NAN))]),("FunctionNodeRandomValue",vec![("Data Type",V::Text("WRONG".into()))])]{
        assert!(matches!(ev(id,&p),V::InvalidInput(_)));
    }
}
#[test]
fn sort_groups_reorder_selected_slots_and_filter_complements(){
    let list=V::List{element:K::Int,values:(0..5).map(V::Int).collect()};
    let weights=V::List{element:K::Float,values:vec![V::Float(0.),V::Float(-1.),V::Float(-2.),V::Float(-3.),V::Float(-4.)]};
    let groups=V::List{element:K::Int,values:vec![V::Int(1),V::Int(0),V::Int(1),V::Int(0),V::Int(1)]};
    let sorted=ev("GeometryNodeSortList",&[("List",list.clone()),("Sort Weight",weights),("Group ID",groups)]);
    let V::List{values,..}=sorted else{panic!()};let ints:Vec<_>=values.iter().map(|v|if let V::Int(x)=v{*x}else{panic!()}).collect();assert_eq!(ints,vec![3,1,4,2,0]);
    let sel=V::List{element:K::Bool,values:vec![V::Bool(true),V::Bool(false),V::Bool(true),V::Bool(false),V::Bool(true)]};
    let filtered=ev("GeometryNodeFilterList",&[("List",list),("Selection",sel),("Output",V::Text("Inverted".into()))]);
    let V::List{values,..}=filtered else{panic!()};assert!(matches!(&values[..],[V::Int(1),V::Int(3)]));
}
#[test]
fn checked_boolean_error_is_explicit_not_empty_success(){
    let open=Mesh::new("open",vec![[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]],vec![Face{vertices:vec![0,1,2],smooth:false,material_index:0}]);
    let closed=Mesh::create_box("closed",[1.;3]);
    assert!(matches!(ev("GeometryNodeMeshBoolean",&[("Mesh 1",V::Geometry(open)),("Mesh 2",V::Geometry(closed)),("Operation",V::Text("UNION".into()))]),V::InvalidInput(_)));
}
#[test]
fn list_type_inside_imported_graph_preserved_and_budget_validated(){
    use aether_nodes::catalog_graph::Graph;
    let graph:Graph=serde_json::from_value(serde_json::json!({"inputs":{"Items":"List"},"nodes":[],"outputs":{"Items":{"port":"Items"}}})).unwrap();
    let p=BTreeMap::from([("Items".into(),V::List{element:K::Text,values:vec![V::Text("x".into())]})]);
    let out=graph.evaluate(&p).unwrap();assert!(matches!(&out["Items"],V::List{element:K::Text,values}if values.len()==1));
    let p=BTreeMap::from([("Items".into(),V::List{element:K::Text,values:vec![V::Int(1)]})]);assert!(graph.evaluate(&p).is_err());
}
