#![forbid(unsafe_code)]
use aether_nodes::{eval_blender_node,CatalogValue as V,ListElementKind as K,MenuItem};
use aether_nodes::catalog_graph::{SocketItemCollection,SocketItem,Kind,ItemMove,Wire,Graph,BakeKey,BakeStore};
use serde::de::IntoDeserializer;
use serde_json::json;
use std::collections::BTreeMap;
fn ev(n:&str,p:impl IntoIterator<Item=(&'static str,V)>)->V{
    eval_blender_node(n,&p.into_iter().map(|(k,v)|(k.to_owned(),v)).collect()).unwrap()
}
fn ids(a:&[i64])->V{V::List{element:K::Int,values:a.iter().map(|x|V::Int(*x)).collect()}}
fn names(a:&[&str])->V{V::List{element:K::Text,values:a.iter().map(|x|V::Text((*x).into())).collect()}}
fn menu()->V{V::Menu{selected:7,items:vec![MenuItem{id:7,name:"Last".into()},MenuItem{id:2,name:"First".into()}]}}
#[test]
fn exact_vectors_serde_legacy_and_budget(){
    let v=ev("FunctionNodeInputIntVector",[("Value",V::IntVec3([16777221,i32::MIN,i32::MAX]))]);
    assert!(matches!(&v,V::IntVec3(x)if *x==[16777221,i32::MIN,i32::MAX]));
    let raw=serde_json::to_value(&v).unwrap();
    assert_eq!(raw,json!({"IntVec3":[16777221,i32::MIN,i32::MAX]}));
    let decoded:V=serde_json::from_value(raw).unwrap();
    assert!(matches!(decoded,V::IntVec3(x)if x==[16777221,i32::MIN,i32::MAX]));
    let old:V=serde_json::from_value(json!({"Vec3":[1.,2.,3.]})).unwrap();assert!(matches!(old,V::Vec3(_)));
    assert!(matches!(ev("FunctionNodeInputVector",[("Value",V::Vec4([0.5,1.,2.,7.]))]),V::Vec4(x)if x==[0.5,1.,2.,7.]));
    assert!(matches!(ev("FunctionNodeInputIntVector",[("Dimensions",V::Int(4)),("Value",V::Vec4([1.,2.,3.,4.]))]),V::InvalidInput(_)));
    assert!(matches!(ev("FunctionNodeInputIntVector",[("Value",V::Vec3([1.5,2.,3.]))]),V::InvalidInput(_)));
    assert!(matches!(ev("FunctionNodeInputVector",[("Value",V::Vec4([1.,2.,3.,f64::NAN]))]),V::InvalidInput(_)));
}
#[test]
fn dynamic_menu_values_and_branches_are_not_label_coercions(){
    let p=[("Menu",menu()),("Item IDs",ids(&[7,2])),("Item Names",names(&["Last","First"])),("Item_7",V::Int(31)),("Item_2",V::Int(57))];
    assert!(matches!(ev("GeometryNodeMenuSwitch",p.clone()),V::Int(31)));
    let mut branch=p.to_vec();branch.push(("Output",V::Text("Item_7".into())));
    assert!(matches!(ev("GeometryNodeMenuSwitch",branch),V::Bool(true)));
    assert!(matches!(ev("FunctionNodeInputMenu",[("Value",V::Text("Last".into()))]),V::InvalidInput(_)));
    let invalid=V::Menu{selected:8,items:vec![MenuItem{id:7,name:"Only".into()}]};
    assert!(matches!(ev("FunctionNodeInputMenu",[("Value",invalid)]),V::InvalidInput(_)));
    let mut conflict=p.clone();conflict[1]=("Item IDs",ids(&[2,7]));
    assert!(matches!(ev("GeometryNodeMenuSwitch",conflict),V::InvalidInput(_)));
    let mut mixed=p.clone();mixed[4]=("Item_2",V::Text("bad".into()));
    assert!(matches!(ev("GeometryNodeMenuSwitch",mixed),V::InvalidInput(_)));
}
#[test]
fn graph_and_bake_transport_typed_new_values(){
    use aether_nodes::catalog_graph::Binding;
    let g=Graph{inputs:BTreeMap::from([("Menu".into(),Kind::Menu),("Int3".into(),Kind::IntVec3),("Four".into(),Kind::Vec4)]),nodes:vec![],outputs:BTreeMap::from([
        ("Menu".into(),Wire{node:None,port:"Menu".into()}),("Int3".into(),Wire{node:None,port:"Int3".into()}),("Four".into(),Wire{node:None,port:"Four".into()})
    ])};
    let encoded=serde_json::to_value(&g).unwrap();
    let g=Graph::import(encoded.into_deserializer()).unwrap();
    let inputs=BTreeMap::from([("Menu".into(),menu()),("Int3".into(),V::IntVec3([16777221,i32::MIN,7])),("Four".into(),V::Vec4([1.,2.,3.,4.]))]);
    let out=g.evaluate(&inputs).unwrap();
    assert_eq!(serde_json::to_value(&out).unwrap(),serde_json::to_value(&inputs).unwrap());
    // Ensure typed literals use the same serde path.
    let literal=Binding::Literal(menu());let val=serde_json::to_value(literal).unwrap();
    assert!(serde_json::from_value::<Binding>(val).is_ok());
    let key=BakeKey{graph:"typed".into(),node:"sample".into(),revision:1,frame:2};
    let mut bake=BakeStore::default();bake.bake(key.clone(),&g,&inputs).unwrap();
    let b=serde_json::to_value(&bake).unwrap();let restored=BakeStore::import(b.into_deserializer()).unwrap();
    assert_eq!(serde_json::to_value(restored.get(&key).unwrap()).unwrap(),serde_json::to_value(Some(inputs)).unwrap());
}
#[test]
fn dynamic_format_parses_identity_order_and_errors(){
    let p=[("Format",V::Text("{} {Value:.2f} {Count:+06d}".into())),("Item IDs",ids(&[2,0,1])),("Item Names",names(&["Label","Count","Value"])),("Item_2",V::Text("abc".into())),("Item_0",V::Int(-7)),("Item_1",V::Float(1.25))];
    assert!(matches!(ev("FunctionNodeFormatString",p),V::Text(x)if x=="abc 1.25 -00007"));
    assert!(matches!(ev("FunctionNodeFormatString",[("Format",V::Text("literal {{braces}}".into()))]),V::Text(x)if x=="literal {braces}"));
    assert!(matches!(ev("FunctionNodeFormatString",[("Format",V::Text("{missing}".into()))]),V::InvalidInput(_)));
    assert!(matches!(ev("FunctionNodeFormatString",[("Format",V::Text("{0:100000f}".into())),("Value",V::Float(1.25))]),V::InvalidInput(_)));
}
#[test]
fn socket_order_and_link_identity_are_independent(){
    let mut c=SocketItemCollection{prefix:"Field_".into(),items:vec![
        SocketItem{id:1,name:"First".into(),kind:Kind::Float,socket_type:Some("FLOAT".into()),structure_type:None,domain:Some("POINT".into()),socket_identifiers:BTreeMap::from([("input".into(),"Field_1".into()),("output".into(),"Grid_1".into())])},
        SocketItem{id:3,name:"Last".into(),kind:Kind::Vec3,socket_type:Some("FLOAT_VECTOR".into()),structure_type:Some("FIELD".into()),domain:None,socket_identifiers:BTreeMap::from([("input".into(),"Field_3".into()),("output".into(),"Grid_3".into())])}
    ],next_identifier:4,active:Some(3)};
    c.validate().unwrap();
    let links=[Wire{node:Some("node".into()),port:c.identifier_for_side(3,"input").unwrap().into()},Wire{node:Some("node".into()),port:c.identifier_for_side(3,"output").unwrap().into()}];
    let last=c.items[1].clone();assert!(c.move_active(ItemMove::Up).unwrap());
    assert_eq!(c.active_index().unwrap(),Some(0));assert_eq!(c.items[0],last);
    assert!(!c.move_active(ItemMove::Up).unwrap());assert_eq!(links[0].port,c.identifier_for_side(3,"input").unwrap());assert_eq!(links[1].port,c.identifier_for_side(3,"output").unwrap());
    assert!(c.move_active(ItemMove::Down).unwrap());assert_eq!(c.active_index().unwrap(),Some(1));
    let encoded=serde_json::to_value(&c).unwrap();
    let decoded:SocketItemCollection=serde_json::from_value(encoded).unwrap();decoded.validate().unwrap();assert_eq!(decoded,c);
    c.remove(1).unwrap();assert_eq!(c.add("New".into(),Kind::Float).unwrap(),4);
    assert!(c.rename(4,"Last".into()).is_err());
    c.next_identifier=3;assert!(c.validate().is_err());
}
#[test]
fn homogeneous_menu_lists_validate_schema_not_only_kind(){
    let different=V::Menu{selected:7,items:vec![MenuItem{id:7,name:"Only".into()}]};
    assert!(matches!(ev("GeometryNodeListLength",[("List",V::List{element:K::Menu,values:vec![menu(),different]})]),V::InvalidInput(_)));
    assert!(matches!(ev("GeometryNodeListLength",[("List",V::List{element:K::IntVec2,values:vec![V::IntVec2([1,2]),V::IntVec2([3,4])]})]),V::Int(2)));
}

