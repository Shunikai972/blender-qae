#![forbid(unsafe_code)]
use aether_nodes::{eval_blender_node, CatalogValue as V, NodeKind, NodeTree};
use std::collections::{BTreeMap,BTreeSet};

fn ico(level:i64,radius:f64,output:&str)->V {
    eval_blender_node("GeometryNodeMeshIcoSphere",&BTreeMap::from([
        ("Subdivisions".into(),V::Int(level)),("Radius".into(),V::Float(radius)),
        ("Output".into(),V::Text(output.into()))
    ])).unwrap()
}

#[test]
fn closed_triangle_lattice_and_corner_seams(){
    for level in 1..=5 {
        let factor=4usize.pow(level-1);
        let V::Geometry(m)=ico(level.into(),1.,"Mesh") else {panic!()};
        assert_eq!((m.vertices.len(),m.edges.len(),m.faces.len()),(10*factor+2,30*factor,20*factor));
        let ordered=|a:u32,b:u32|(a.min(b),a.max(b));
        let edges:BTreeSet<_>=m.edges.iter().map(|&[a,b]|ordered(a,b)).collect();
        assert_eq!(edges.len(),m.edges.len());
        let mut uses=BTreeMap::new();
        for f in &m.faces {
            assert_eq!(f.vertices.len(),3);
            for i in 0..3 {
                let key=ordered(f.vertices[i],f.vertices[(i+1)%3]);
                assert!(edges.contains(&key));
                *uses.entry(key).or_insert(0)+=1;
            }
        }
        assert!(uses.values().all(|&n|n==2));
        let V::List{values,..}=ico(level.into(),1.,"UV Map") else {panic!()};
        assert_eq!(values.len(),m.faces.len()*3);
        let mut pole=BTreeSet::new();
        for (&idx,uv) in m.faces.iter().flat_map(|f|&f.vertices).zip(values) {
            if idx==0 {
                let V::Vec3(u)=uv else {panic!()};
                pole.insert(u[0].to_bits());
            }
        }
        assert_eq!(pole.len(),5);
    }
}

#[test]
fn linked_limits_and_degenerate_radius(){
    let V::Geometry(m)=ico(-1,0.,"Mesh") else {panic!()};
    assert_eq!(m.vertices,vec![[0.;3];12]);
    assert_eq!(m.edges.len(),30);
    assert_eq!(m.faces.len(),20);
    assert!(matches!(ico(10,1.,"Mesh"),V::InvalidInput(_)));
    assert!(matches!(ico(1,f64::NAN,"Mesh"),V::InvalidInput(_)));
}

#[test]
fn legacy_node_uses_same_icosahedral_lattice(){
    let mut t=NodeTree::new("legacy","GeometryNodeTree");
    t.add_node("ico","Ico",NodeKind::MeshIcoSphere{radius:-1.25,subdivisions:2});
    t.add_node("out","Output",NodeKind::GroupOutput);
    t.link("ico","Geometry","out","Geometry");
    let a=t.evaluate_geometry().unwrap().unwrap();
    let V::Geometry(b)=ico(2,1.25,"Mesh") else {panic!()};
    assert_eq!(a.vertices,b.vertices);
    assert_eq!(a.edges,b.edges);
    assert_eq!(a.faces.len(),80);
}
