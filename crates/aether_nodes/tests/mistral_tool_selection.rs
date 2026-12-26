//! Mesh scalar tool selection checks based on pinned Blender node_geo_tool_selection.cc.
//! No claim of live GUI context, field adaptation, or non-mesh modes.
use aether_geometry::{Mesh, CustomAttribute, AttributeValues};
use aether_nodes::{eval_blender_node,CatalogValue as V};
use std::collections::BTreeMap;
#[test]
fn selection_reads_real_mesh_attributes() {
    let mut m=Mesh::create_box("fixture",[1.,1.,1.]);
    let n=m.vertices.len();let e=m.edges.len();let f=m.faces.len();
    let mut points=vec![false;n];points[0]=true;
    let mut edges=vec![false;e];assert!(e>1);edges[1]=true;
    let mut faces=vec![false;f];faces[0]=true;
    for (name,domain,values) in [(".select_vert","POINT",points),(".select_edge","EDGE",edges),(".select_poly","FACE",faces)] {
        m.custom_attributes.push(CustomAttribute{name:name.into(),domain:domain.into(),values:AttributeValues::Bool(values)});
    }
    let mut mask=vec![0.0f32;n];mask[0]=1.0;mask[1]=0.25;
    m.custom_attributes.push(CustomAttribute{name:".sculpt_mask".into(),domain:"POINT".into(),values:AttributeValues::Float(mask)});
    let mut inp=BTreeMap::new();inp.insert("Geometry".into(),V::Geometry(m));
    let read=|inp:&BTreeMap<String,V>|eval_blender_node("GeometryNodeToolSelection",inp);
    assert!(matches!(read(&BTreeMap::new()),Some(V::InvalidInput(_))));
    assert!(matches!(read(&inp),Some(V::InvalidInput(_))));
    inp.insert("Mode".into(),V::Text("EDIT".into()));
    for (domain,index,want) in [("POINT",0,true),("POINT",1,false),("EDGE",0,false),("EDGE",1,true),("FACE",0,true),("FACE",1,false),("CORNER",0,true)] {
        inp.insert("Domain".into(),V::Text(domain.into()));inp.insert("Index".into(),V::Int(index));
        assert!(matches!(read(&inp),Some(V::Bool(actual)) if actual==want),"{domain} {index}");
    }
    inp.insert("Domain".into(),V::Text("POINT".into()));inp.insert("Index".into(),V::Int(-1));
    assert!(matches!(read(&inp),Some(V::InvalidInput(_))));
    inp.insert("Mode".into(),V::Text("SCULPT".into()));inp.insert("Index".into(),V::Int(0));
    assert!(matches!(read(&inp),Some(V::Bool(false))));
    inp.insert("Index".into(),V::Int(1));assert!(matches!(read(&inp),Some(V::Bool(true))));
    inp.insert("Output".into(),V::Text("FLOAT".into()));assert!(matches!(read(&inp),Some(V::Float(x)) if (x-0.75).abs()<1e-8));
    inp.insert("Mode".into(),V::Text("OBJECT".into()));assert!(matches!(read(&inp),Some(V::Float(1.0))));
    inp.insert("Geometry".into(),V::Geometry(Mesh::create_box("empty_attrs",[1.,1.,1.])));
    inp.insert("Mode".into(),V::Text("EDIT".into()));inp.remove("Output");
    assert!(matches!(read(&inp),Some(V::Bool(false))));
    inp.insert("Mode".into(),V::Text("SCULPT".into()));assert!(matches!(read(&inp),Some(V::Bool(true))));
    inp.clear();inp.insert("Selection".into(),V::Bool(false));assert!(matches!(read(&inp),Some(V::Bool(false))));
}
