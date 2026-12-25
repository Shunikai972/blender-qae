#![forbid(unsafe_code)]
use aether_geometry::{Mesh,UvLayer,AttributeValues,CustomAttribute};
use aether_modifiers::multires_w2::*;
use aether_modifiers::ModifierSpec;
#[test]fn multilevel_detail_propagates_and_higher_residual_remains(){
 let mut m=MultiresControl::new(Mesh::create_box("c",[2.;3])).unwrap();m.add_level().unwrap();m.add_level().unwrap();
 let a=m.evaluate_control(1).unwrap();let b=m.evaluate_control(2).unwrap();
 let mut fine=b.clone();fine.vertices[5][2]+=0.125;m.replace_control_level(2,&fine).unwrap();let mut coarse=a.clone();for v in &mut coarse.vertices{v[0]+=0.3}
 m.replace_control_level(1,&coarse).unwrap();let out=m.evaluate_control(2).unwrap();
 for (i,p)in out.vertices.iter().enumerate(){assert!((p[0]-fine.vertices[i][0]-0.3).abs()<1e-10);assert!((p[2]-fine.vertices[i][2]).abs()<1e-10)}
 assert!(m.replace_control_level(1,&fine).is_err());assert!(m.evaluate_control(3).is_err());
}
#[test]fn linear_attribute_stencils_respect_uv_seams(){
 let mut mesh=Mesh::create_box("c",[2.;3]);mesh.uv_layers.push(UvLayer{name:"UV".into(),face_corner_uvs:mesh.faces.iter().enumerate().map(|(i,f)|f.vertices.iter().map(|&v|[i as f32,mesh.vertices[v as usize][0]as f32]).collect()).collect()});
 mesh.custom_attributes.push(CustomAttribute{name:"point".into(),domain:"POINT".into(),values:AttributeValues::Float(vec![3.;mesh.vertices.len()])});
 let sub=subdivide_control_with_attributes(&mesh).unwrap();assert_eq!(sub.vertices.len(),26);assert_eq!(sub.faces.len(),24);
 for (i,uv)in sub.uv_layers[0].face_corner_uvs.iter().enumerate(){assert!(uv.iter().all(|v|v[0]==(i/4) as f32));}
 let AttributeValues::Float(w)=&sub.custom_attributes[0].values else{panic!("attr")};assert_eq!(w, &vec![3.;26]);
}
#[test]fn checked_stack_reports_first_topology_change(){let mesh=Mesh::create_box("c",[2.;3]);let steps=[StackEntry{name:"disabled".into(),enabled:false,spec:ModifierSpec::Subsurf{levels:3}},StackEntry{name:"smooth".into(),enabled:true,spec:ModifierSpec::Smooth{factor:0.25,iterations:1,use_axis:[true;3]}},StackEntry{name:"sub".into(),enabled:true,spec:ModifierSpec::Subsurf{levels:1}}];
 let(out,status)=evaluate_stack_checked(&mesh,&steps).unwrap();assert_eq!(out.faces.len(),24);assert!(status[0].source_identity_preserved);assert!(status[1].source_identity_preserved);assert!(!status[2].source_identity_preserved);}


#[test]fn displacement_eraser_blends_surface_toward_base(){
 let mut m=MultiresControl::new(Mesh::create_box("c",[2.;3])).unwrap();m.add_level().unwrap();let rest=m.evaluate_surface(1).unwrap();let mut edit=rest.clone();for p in &mut edit.vertices{p[2]+=0.12}
 m.replace_surface_level(1,&edit,1e-10).unwrap();let weights=vec![0.5;edit.vertices.len()];m.erase_surface_detail(1,&weights,0.5,1e-10).unwrap();let r=m.evaluate_surface(1).unwrap();
 for(a,b)in r.vertices.iter().zip(rest.vertices){assert!((a[2]-b[2]-0.09).abs()<2e-10)}
 assert!(m.erase_surface_detail(1,&[1.],0.5,1e-10).is_err());
}

#[test]fn surface_edit_solver_reaches_tolerance_before_commit(){let mut m=MultiresControl::new(Mesh::create_box("c",[2.;3])).unwrap();m.add_level().unwrap();let mut edit=m.evaluate_surface(1).unwrap();edit.vertices[8][2]+=0.08;m.replace_surface_level(1,&edit,1e-10).unwrap();let actual=m.evaluate_surface(1).unwrap();for(a,b)in actual.vertices.iter().zip(edit.vertices){for k in 0..3{assert!((a[k]-b[k]).abs()<=1.1e-10)}}}
