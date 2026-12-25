#![forbid(unsafe_code)]
use aether_nodes::{eval_blender_node,CatalogValue as V,catalog_graph::{Graph,BakeKey,BakeStore}};
use aether_geometry::{Mesh,Face};
use std::collections::BTreeMap;
#[test]
fn explicit_bake_roundtrip_isolated_by_frame_revision_and_deletion(){
    let graph:Graph=serde_json::from_value(serde_json::json!({"inputs":{"Count":"Int"},"nodes":[],"outputs":{"Count":{"port":"Count"}}})).unwrap();
    let key=BakeKey{graph:"g".into(),node:"bake".into(),revision:1,frame:1};
    let params=|n|BTreeMap::from([("Count".into(),V::Int(n))]);
    let mut store=BakeStore::default();assert!(store.is_empty());
    assert!(matches!(store.bake(key.clone(),&graph,&params(37)).unwrap()["Count"],V::Int(37)));
    let blob=serde_json::to_vec(&store).unwrap();let mut codec=serde_json::Deserializer::from_slice(&blob);
    let mut store=BakeStore::import(&mut codec).unwrap();codec.end().unwrap();
    assert!(matches!(store.evaluate(&key,&graph,&params(99)).unwrap()["Count"],V::Int(37)));
    let mut key2=key.clone();key2.frame=2;
    assert!(matches!(store.evaluate(&key2,&graph,&params(99)).unwrap()["Count"],V::Int(99)));
    key2.frame=1;key2.revision=2;
    assert!(matches!(store.evaluate(&key2,&graph,&params(99)).unwrap()["Count"],V::Int(99)));
    assert!(store.delete(&key).unwrap());assert!(store.is_empty());
    assert!(matches!(store.evaluate(&key,&graph,&params(99)).unwrap()["Count"],V::Int(99)));
}
#[test]
fn corrupted_bake_does_not_replace_valid_value(){
    let graph:Graph=serde_json::from_value(serde_json::json!({"inputs":{"Count":"Int"},"nodes":[],"outputs":{"Count":{"port":"Count"}}})).unwrap();
    let key=BakeKey{graph:"g".into(),node:"bake".into(),revision:1,frame:7};let mut store=BakeStore::default();
    let good=BTreeMap::from([("Count".into(),V::Int(37))]);let bad=BTreeMap::from([("Count".into(),V::Text("bad".into()))]);
    store.bake(key.clone(),&graph,&good).unwrap();assert!(store.bake(key.clone(),&graph,&bad).is_err());
    assert!(matches!(store.get(&key).unwrap().unwrap()["Count"],V::Int(37)));
    let mut data=serde_json::to_value(store).unwrap();data["version"]=serde_json::json!(99);
    assert!(BakeStore::import(data).is_err());
}
#[test]
fn rejects_bowtie_ngon_instead_of_returning_overlapping_faces(){
    let m=Mesh::new("bowtie",vec![[0.,0.,0.],[2.,2.,0.],[0.,2.,0.],[2.,0.,0.],[1.,-1.,0.]],vec![Face{vertices:vec![0,1,2,3,4],smooth:false,material_index:0}]);
    let p=BTreeMap::from([("Mesh".into(),V::Geometry(m)),("N-gon Method".into(),V::Text("Clip".into()))]);
    assert!(matches!(eval_blender_node("GeometryNodeTriangulate",&p),Some(V::InvalidInput(_))));
}
#[test]
fn open_offset_may_cross_spline_but_validity_flags_original_boundary(){
    let mut m=Mesh::new("curves",vec![[0.,0.,0.],[1.,0.,0.],[2.,0.,0.],[5.,0.,0.],[5.,1.,0.]],vec![]);m.edges=vec![[0,1],[1,2],[3,4]];
    let mut p=BTreeMap::from([("Curve".into(),V::Geometry(m)),("Index".into(),V::Int(2)),("Offset".into(),V::Int(1))]);
    assert!(matches!(eval_blender_node("GeometryNodeOffsetPointInCurve",&p),Some(V::Int(3))));
    p.insert("Output".into(),V::Text("Is Valid Offset".into()));assert!(matches!(eval_blender_node("GeometryNodeOffsetPointInCurve",&p),Some(V::Bool(false))));
}
#[test]
fn named_curve_data_uses_per_spline_resolution_and_no_gap_length(){
    let mut m=Mesh::new("curves",vec![[0.,0.,0.],[1.,0.,0.],[2.,2.,0.],[10.,0.,0.],[12.,0.,0.]],vec![]);m.edges=vec![[0,1],[1,2],[3,4]];
    let mut p=BTreeMap::from([("Curve".into(),V::Geometry(m)),("Index".into(),V::Int(4)),("Output".into(),V::Text("Length".into()))]);
    assert!(matches!(eval_blender_node("GeometryNodeSplineLength",&p),Some(V::Float(x))if x==2.));
    p.insert("Output".into(),V::Text("Index".into()));assert!(matches!(eval_blender_node("GeometryNodeSplineParameter",&p),Some(V::Int(1))));
}
