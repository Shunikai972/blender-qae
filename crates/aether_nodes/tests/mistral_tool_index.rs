use aether_geometry::{Mesh, AttributeValues};
use aether_nodes::{context_nodes::eval_context_node,CatalogValue as V};
use std::collections::BTreeMap;
#[test]
fn invalid_tool_index_never_means_every_element() {
    let mut inputs=BTreeMap::new();
    let mesh=Mesh::create_box("fixture",[1.0,1.0,1.0]);
    let n=mesh.faces.len();let v=mesh.vertices.len();
    inputs.insert("Geometry".into(),V::Geometry(mesh));
    for (node,count,attr) in [("GeometryNodeToolSetFaceSet",n,".sculpt_face_set"),("GeometryNodeToolSetSelection",v,".select_vert")] {
        inputs.insert("Face Set".into(),V::Int(7));
        for bad in [V::Int(-1),V::Int(count as i64),V::Int(i64::MAX),V::Float(1.0),V::Text("bad".into())] {
            inputs.insert("Index".into(),bad);
            assert!(matches!(eval_context_node(node,&inputs),Some(V::InvalidInput(_))),"{node}: invalid index must not mutate whole geometry");
        }
        inputs.insert("Index".into(),V::Int(0));
        inputs.insert("Selection".into(),V::Text("bad".into()));
        assert!(matches!(eval_context_node(node,&inputs),Some(V::InvalidInput(_))));
        inputs.remove("Selection");
        let Some(V::Geometry(one))=eval_context_node(node,&inputs) else {panic!("{node}: valid index failed")};
        let one=one.custom_attributes.iter().find(|a|a.name==attr).unwrap();
        match &one.values {AttributeValues::Bool(values)=>assert_eq!(values.iter().filter(|x|**x).count(),1),AttributeValues::Int(values)=>assert_eq!(values.iter().filter(|x|**x==7).count(),1),_=>panic!("invalid attribute")};
        inputs.remove("Index");
        let Some(V::Geometry(all))=eval_context_node(node,&inputs) else {panic!("{node}: absent index failed")};
        let all=all.custom_attributes.iter().find(|a|a.name==attr).unwrap();
        match &all.values {AttributeValues::Bool(values)=>assert!(values.iter().all(|x|*x)),AttributeValues::Int(values)=>assert!(values.iter().all(|x|*x==7)),_=>panic!("invalid attribute")};
    }
    inputs.insert("Face Set".into(),V::Int(i64::MAX));
    assert!(matches!(eval_context_node("GeometryNodeToolSetFaceSet",&inputs),Some(V::InvalidInput(_))));
}
