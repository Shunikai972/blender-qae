#![forbid(unsafe_code)]
use aether_bmesh::modal_w2::*;
use aether_geometry::{Face,Mesh,TopologyGraph,UvLayer,AttributeValues,CustomAttribute};
use std::collections::BTreeMap;
fn mesh()->Mesh{
 let mut m=Mesh::new("strip",vec![[0.,0.,0.],[1.,0.,0.],[2.,0.,0.],[0.,1.,0.],[1.,1.,0.],[2.,1.,0.]],vec![Face{vertices:vec![0,1,4,3],material_index:0,smooth:true},Face{vertices:vec![1,2,5,4],material_index:1,smooth:true}]);
 m.uv_layers.push(UvLayer{name:"seam".into(),face_corner_uvs:m.faces.iter().enumerate().map(|(i,f)|f.vertices.iter().map(|&v|[m.vertices[v as usize][0]as f32+i as f32*10.,m.vertices[v as usize][1]as f32]).collect()).collect()});m.custom_attributes.push(CustomAttribute{name:"point-x".into(),domain:"POINT".into(),values:AttributeValues::Float(m.vertices.iter().map(|v|v[0]as f32).collect())});m
}
#[test]fn loopcuts_propagate_preserve_uv_seam(){let m=mesh();let x=loop_cut(&m,[0,3],&[0.25,0.75]).unwrap();assert_eq!(x.inserted_vertices.len(),6);assert_eq!(x.mesh.faces.len(),6);assert_eq!(TopologyGraph::from_mesh(&x.mesh).euler_characteristic,1);
 for(i,f)in x.mesh.faces.iter().enumerate(){for(j,&v)in f.vertices.iter().enumerate(){let p=x.mesh.vertices[v as usize];let uv=x.mesh.uv_layers[0].face_corner_uvs[i][j];assert!((uv[0]as f64-p[0]-f.material_index as f64*10.).abs()<1e-6);assert!((uv[1]as f64-p[1]).abs()<1e-6);}}
 assert!(loop_cut(&m,[0,3],&[0.5,0.4]).is_err());assert!(loop_cut(&m,[0,2],&[0.5]).is_err());}
#[test]fn knife_plane_splits_faces_and_is_atomic(){let m=mesh();let x=knife_plane(&m,[0.45,0.,0.],[1.,0.,0.],1e-8).unwrap();assert_eq!(x.mesh.faces.len(),3);assert_eq!(x.inserted_vertices.len(),2);assert!((x.mesh.surface_area()-2.).abs()<1e-12);assert!(knife_plane(&m,[0.;3],[0.;3],1e-8).is_err());}
#[test]fn slide_has_clamp_and_repeatable_preview(){let m=mesh();let rs=BTreeMap::from([(1,[Some(0),Some(2)])]);let a=vertex_slide(&m,&rs,0.25,true).unwrap();assert_eq!(a.vertices[1],[1.25,0.,0.]);assert_eq!(vertex_slide(&m,&rs,-2.,true).unwrap().vertices[1],m.vertices[0]);assert!(vertex_slide(&m,&BTreeMap::from([(1,[None,Some(5)])]),0.5,true).is_err());assert_eq!(m.vertices[1],[1.,0.,0.]);}

#[test]fn concave_knife_creates_three_separate_cycles(){
 let v=vec![[0.,0.,0.],[4.,0.,0.],[4.,4.,0.],[3.,4.,0.],[3.,1.,0.],[1.,1.,0.],[1.,4.,0.],[0.,4.,0.]];
 let m=Mesh::new("U",v,vec![Face{vertices:(0..8).collect(),material_index:0,smooth:true}]);
 let r=knife_plane(&m,[0.,2.,0.],[0.,1.,0.],1e-8).unwrap();
 assert_eq!(r.inserted_edges.len(),2);assert_eq!(r.mesh.faces.len(),3);assert_eq!(r.inserted_vertices.len(),4);
 // Sum polygon Newell areas handles the concave lower ring correctly.
 assert!((r.mesh.polygon_area_sum()-10.).abs()<1e-8);assert_eq!(TopologyGraph::from_mesh(&r.mesh).euler_characteristic,1);
}

#[test]fn explicit_even_edge_slide_interpolates_from_active_chord(){
 let m=mesh();let rails=BTreeMap::from([(1,[Some(2),Some(0)]),(4,[Some(5),Some(3)])]);
 let options=EdgeSlideOptions{factor:0.25,even:true,flipped:false,clamp:true,active_vertex:1,unclamped_side:0};
 let a=edge_slide(&m,&rails,options).unwrap();assert_eq!(a.vertices[1],[1.25,0.,0.]);assert_eq!(a.vertices[4],[1.25,1.,0.]);
 let mut bad=options;bad.active_vertex=0;assert!(edge_slide(&m,&rails,bad).is_err());
}

#[test]fn transform_vertex_slide_even_distance_and_clamp_direct_rails(){
 let mut mesh=Mesh::new("two wires",vec![[0.,0.,0.],[2.,0.,0.],[0.,0.,0.],[0.,4.,0.]],vec![]);mesh.edges=vec![[0,1],[2,3]];
 let rails=std::collections::BTreeMap::from([(0,1),(2,3)]);
 let mut opt=VertSlideOptions{factor:0.4,even:true,flipped:false,clamp:true,active_vertex:0};
 let a=transform_vertex_slide(&mesh,&rails,opt).unwrap();assert_eq!(a.vertices[0],[0.8,0.,0.]);assert_eq!(a.vertices[2],[0.,0.8,0.]);
 opt.flipped=true;let b=transform_vertex_slide(&mesh,&rails,opt).unwrap();assert_eq!(b.vertices[0],[1.2,0.,0.]);assert_eq!(b.vertices[2],[0.,3.2,0.]);
 opt.even=false;opt.flipped=false;opt.factor=-0.3;let c=transform_vertex_slide(&mesh,&rails,opt).unwrap();assert_eq!(c.vertices,mesh.vertices);
 opt.clamp=false;let d=transform_vertex_slide(&mesh,&rails,opt).unwrap();assert_eq!(d.vertices[0],[-0.6,0.,0.]);assert_eq!(d.vertices[2],[0.,-1.2,0.]);
}

#[test]fn slide_rejects_invalid_selected_edges(){
 for (edge,rail) in [([1,99],[None,Some(99)]),([1,1],[None,Some(1)])]{
  let mut m=mesh();
  m.edges.push(edge);
  let rails=BTreeMap::from([(1,rail)]);
  assert!(vertex_slide(&m,&rails,0.25,true).is_err());
 }
}

#[test]fn knife_ignores_absent_and_stale_face_normals(){
 let m=mesh();
 let expected=knife_plane(&m,[0.45,0.,0.],[1.,0.,0.],1e-8).unwrap();
 let mut absent=m.clone();absent.face_normals.clear();
 let a=knife_plane(&absent,[0.45,0.,0.],[1.,0.,0.],1e-8).unwrap();
 let mut stale=m.clone();let count=stale.faces.len();stale.face_normals=vec![[99.,0.,0.];count];
 let b=knife_plane(&stale,[0.45,0.,0.],[1.,0.,0.],1e-8).unwrap();
 let faces=|m:&Mesh|m.faces.iter().map(|f|f.vertices.clone()).collect::<Vec<_>>();
 for x in [&a,&b]{
  assert_eq!(x.mesh.vertices,expected.mesh.vertices);
  assert_eq!(faces(&x.mesh),faces(&expected.mesh));
  assert_eq!(x.inserted_vertices,expected.inserted_vertices);
  assert_eq!(x.inserted_edges,expected.inserted_edges);
 }
}

#[test]fn legacy_slide_rejects_overflow(){
 let mut m=Mesh::new("overflow",vec![[f64::MAX,0.,0.],[-f64::MAX,0.,0.]],vec![]);
 m.edges=vec![[0,1]];
 let rails=BTreeMap::from([(0,[None,Some(1)])]);
 assert!(vertex_slide(&m,&rails,2.,false).is_err());
}
