#![forbid(unsafe_code)]
use aether_geometry::{AttributeValues as A,CustomAttribute,Face,Mesh};
use aether_nodes::{eval_blender_node,CatalogValue as V};
use std::collections::BTreeMap;
fn tri()->Mesh{Mesh::new("source",vec![[0.,0.,0.],[2.,0.,0.],[0.,2.,0.]],vec![Face{vertices:vec![0,1,2],smooth:false,material_index:0}])}
fn eval(m:Mesh,p:&[(&str,V)])->V{
    let mut keys:BTreeMap<String,V>=p.iter().map(|(k,v)|(k.to_string(),v.clone())).collect();
    keys.insert("Mesh".into(),V::Geometry(m));
    eval_blender_node("GeometryNodeDistributePointsOnFaces",&keys).expect("routed node")
}
#[test]
fn rejects_bad_fields_and_parameters_without_passing_input_through(){
    let mut m=tri();
    m.custom_attributes.push(CustomAttribute{name:"bad".into(),domain:"POINT".into(),values:A::Float(vec![1.])});
    for p in [vec![("Selection",V::Text("bad".into()))],vec![("Density",V::Float(f64::NAN))],vec![("Density",V::Float(1e12))],
              vec![("Mode",V::Text("NOT_A_MODE".into()))],vec![("Density Factor",V::Text("missing".into())),("Mode",V::Text("POISSON".into()))]]{
        assert!(matches!(eval(m.clone(),&p),V::InvalidInput(_)));
    }
}
#[test]
fn poisson_distance_and_deterministic_seeds(){
    let mut p=vec![("Mode",V::Text("POISSON".into())),("Density Max",V::Float(80.)),("Distance Min",V::Float(0.13)),("Seed",V::Int(-9))];
    let V::Geometry(m)=eval(tri(),&p) else{panic!()};let V::Geometry(repeat)=eval(tri(),&p) else{panic!()};
    assert_eq!(repeat.vertices,m.vertices);assert!(m.vertices.len()>3);
    assert!(m.vertices.iter().enumerate().all(|(i,a)|m.vertices[..i].iter().all(|b|(0..3).map(|k|(a[k]-b[k]).powi(2)).sum::<f64>()>=0.13f64.powi(2)-1e-8)));
    p.push(("Seed",V::Int(17)));let V::Geometry(other)=eval(tri(),&p) else{panic!()};assert_ne!(m.vertices,other.vertices);
}
#[test]
fn malformed_vdb_and_dim_overflow_are_not_empty_successes(){
    for volume in [V::Bytes(vec![0,1,2]),V::Grid {dims:[usize::MAX,4,0],voxel_size:1.,origin:[0.;3],values:vec![]}]{
        let p=BTreeMap::from([("Volume".into(),volume),("Mode".into(),V::Text("RANDOM".into()))]);
        assert!(matches!(eval_blender_node("GeometryNodeDistributePointsInVolume",&p),Some(V::InvalidInput(_))));
    }
}
#[test]
fn rejects_broken_instance_transforms_and_preserves_wire_geometry(){
    let mesh=tri();let input=V::Instances{mesh:mesh.clone(),locations:vec![[1.;3]],rotations:vec![],scales:vec![[1.;3]]};
    let p=BTreeMap::from([("Geometry".into(),input)]);
    assert!(matches!(eval_blender_node("GeometryNodeRealizeInstances",&p),Some(V::InvalidInput(_))));
    let mut wire=Mesh::new("wire",vec![[0.;3],[0.,0.,1.]],vec![]);wire.edges=vec![[0,1]];
    let input=V::Instances{mesh:wire,locations:vec![[1.;3],[2.;3]],rotations:vec![[0.;3];2],scales:vec![[1.;3];2]};
    let Some(V::Geometry(m))=eval_blender_node("GeometryNodeRealizeInstances",&BTreeMap::from([("Geometry".into(),input)]))else{panic!()};
    assert_eq!(m.edges,vec![[0,1],[2,3]]);
}
#[test]
fn malformed_triangle_indices_rejected(){
    let mut m=tri();m.faces[0].vertices[1]=100;
    assert!(matches!(eval(m,&[]),V::InvalidInput(_)));
}
#[test]
fn invalid_mode_negative_budget_and_huge_curve_count(){
    let mut m=tri();m.faces.clear();m.edges=vec![[0,1],[1,2]];
    let mut p=BTreeMap::from([("Curve".into(),V::Geometry(m)),("Count".into(),V::Int(i64::MAX))]);
    assert!(matches!(eval_blender_node("GeometryNodeResampleCurve",&p),Some(V::InvalidInput(_))));
    p.insert("Mode".into(),V::Text("MADE_UP".into()));
    assert!(matches!(eval_blender_node("GeometryNodeCurveToPoints",&p),Some(V::InvalidInput(_))));
}
