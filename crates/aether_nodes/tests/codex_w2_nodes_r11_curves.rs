#![forbid(unsafe_code)]
use aether_nodes::{eval_blender_node,evaluate_spline,CatalogValue as V};
use std::collections::BTreeMap;
fn run(id:&str,p:&[(&str,V)])->V{
    let sockets:BTreeMap<_,_>=p.iter().map(|(k,v)|(k.to_string(),v.clone())).collect();
    eval_blender_node(id,&sockets).unwrap()
}
#[test]
fn cubic_respects_both_handles(){
    let V::Geometry(m)=run("GeometryNodeCurvePrimitiveBezierSegment",&[
        ("Start Handle",V::Vec3([-1.,2.,0.])),("End Handle",V::Vec3([1.,2.,0.])),("Resolution",V::Int(2))
    ]) else{panic!()};
    assert_eq!(m.vertices.len(),2);
    assert_eq!(evaluate_spline(&m).unwrap().vertices[1],[0.,1.5,0.]);
}
#[test]
fn line_signed_direction(){
    let V::Geometry(m)=run("GeometryNodeCurvePrimitiveLine",&[
        ("Mode",V::Text("DIRECTION".into())),("Direction",V::Vec3([0.,3.,0.])),("Length",V::Float(-2.))
    ]) else{panic!()};
    assert_eq!(m.vertices[1],[0.,-2.,0.]);
}
#[test]
fn circle_has_closing_edge_and_rejects_excessive_count(){
    let id="GeometryNodeCurvePrimitiveCircle";
    let V::Geometry(m)=run(id,&[]) else{panic!()};
    assert_eq!(m.edges.last(),Some(&[31,0]));
    assert!(matches!(run(id,&[("Resolution",V::Int(i32::MAX as i64))]),V::InvalidInput(_)));
}
#[test]
fn arc_three_points_and_center(){
    let V::Geometry(m)=run("GeometryNodeCurveArc",&[
        ("Mode",V::Text("POINTS".into())),("Middle",V::Vec3([0.,1.,0.])),("Connect Center",V::Bool(true)),("Resolution",V::Int(3))
    ]) else{panic!()};
    assert_eq!(m.edges.last(),Some(&[3,0]));
    assert_eq!(m.vertices[3],[0.;3]);
    assert!((m.vertices[1][1]-1.).abs()<1e-6);
}
#[test]
fn quad_invalid_mode_and_nonfinite_width(){
    let id="GeometryNodeCurvePrimitiveQuadrilateral";
    assert!(matches!(run(id,&[("Mode",V::Text("UNKNOWN".into()))]),V::InvalidInput(_)));
    assert!(matches!(run(id,&[("Width",V::Float(f64::INFINITY))]),V::InvalidInput(_)));
}
#[test]
fn kite_clamps_bottom_only(){
    let V::Geometry(m)=run("GeometryNodeCurvePrimitiveQuadrilateral",&[
        ("Mode",V::Text("KITE".into())),("Bottom Height",V::Float(-1.)),("Top Height",V::Float(-2.))
    ]) else{panic!()};
    assert_eq!(m.vertices[0][1],0.);
    assert_eq!(m.vertices[2][1],-2.);
}
