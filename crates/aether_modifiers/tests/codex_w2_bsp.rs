#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face,TopologyGraph};
use aether_modifiers::advanced::{apply_boolean_csg_checked,apply_boolean_csg_with_limits,BooleanOp,BooleanLimits};
fn pair(dx:[f64;3])->(Mesh,Mesh){let a=Mesh::create_box("a",[2.;3]);let mut b=Mesh::create_box("b",[2.;3]);for v in &mut b.vertices{for j in 0..3{v[j]+=dx[j]}}b.recompute_normals();(a,b)}
#[test]fn no_silent_bsp_depth_loss_or_partial_mutation(){
 let(a,b)=pair([0.45,0.4,0.25]);let av=a.vertices.clone();let bv=b.vertices.clone();
 let e=apply_boolean_csg_with_limits(&a,&b,BooleanOp::Union,BooleanLimits{max_depth:1,work_vertices:16_000_000}).unwrap_err();
 assert!(e.contains("depth budget"),"{e}");assert_eq!(a.vertices,av);assert_eq!(b.vertices,bv);
 let e=apply_boolean_csg_with_limits(&a,&b,BooleanOp::Difference,BooleanLimits{max_depth:256,work_vertices:1}).unwrap_err();assert!(e.contains("work"));
}
#[test]fn overlapping_boxes_have_manifold_volume(){
 let(a,b)=pair([0.45,0.4,0.25]);for(op,v)in [(BooleanOp::Union,11.66),(BooleanOp::Difference,3.66),(BooleanOp::Intersection,4.34)]{
  let(m,_)=apply_boolean_csg_checked(&a,&b,op).unwrap();assert!(TopologyGraph::from_mesh(&m).is_watertight_manifold());assert!((m.signed_volume()-v).abs()<1e-8);}
}
#[test]fn open_operand_explicitly_refused_not_fabricated_solid(){
 let (a,_)=pair([0.;3]);let b=Mesh::new("open",vec![[0.,0.,0.],[1.,0.,0.],[0.,1.,0.]],vec![Face{vertices:vec![0,1,2],smooth:false,material_index:0}]);assert!(apply_boolean_csg_checked(&a,&b,BooleanOp::Union).unwrap_err().contains("nonmanifold/open"));
}