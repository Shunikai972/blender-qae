#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face,TopologyGraph};
use aether_sculpt::{dyntopo_w2::*,SculptStrokeParams,BrushFalloff};
fn grid()->Mesh{let mut p=vec![];for y in 0..=4{for x in 0..=4{p.push([x as f64/4.,y as f64/4.,0.])}}
 let mut f=vec![];for y in 0..4{for x in 0..4{let i=y*5+x;for v in [vec![i,i+1,i+6],vec![i,i+6,i+5]]{f.push(Face{vertices:v,material_index:0,smooth:true})}}}Mesh::new("m",p,f)}
#[test]fn refine_detail_conforming_and_mask_interpolation(){let m=grid();let mask:Vec<_>=m.vertices.iter().map(|v|v[0]as f32).collect();
 let o=DetailOptions{center:[0.5,0.5,0.],radius:2.,edge_length:0.12,passes:3,collapse:false,symmetry:[false;3]};let r=adaptive_detail(&m,&mask,o).unwrap();
 assert!(r.splits>0);assert!(r.mesh.faces.len()>m.faces.len());assert!((r.mesh.surface_area()-1.).abs()<1e-8);let g=TopologyGraph::from_mesh(&r.mesh);assert_eq!(g.euler_characteristic,1);assert_eq!(g.connected_components,1);assert!(g.is_orientable_consistent);
 for(&v,&w)in r.mesh.vertices.iter().zip(&r.mask){assert!((v[0]-w as f64).abs()<1e-6)}assert!(adaptive_detail(&m,&[0.],o).is_err());}
#[test]fn coarsen_keeps_manifold_and_winding(){let m=grid();let r=adaptive_detail(&m,&vec![0.;m.vertices.len()],DetailOptions{center:[0.5,0.5,0.],radius:2.,edge_length:0.6,passes:6,collapse:true,symmetry:[false;3]}).unwrap();
 assert!(r.collapses>0);assert!(r.mesh.faces.len()<m.faces.len());assert!((r.mesh.surface_area()-1.).abs()<1e-8);assert_eq!(TopologyGraph::from_mesh(&r.mesh).euler_characteristic,1);}
#[test]fn arc_length_stroke_independent_of_segment_sampling(){let m=grid();let p=SculptStrokeParams::draw_dab([0.;3],0.7,0.4,BrushFalloff::Linear,[false;3]);let w=vec![0.;m.vertices.len()];let a=stroke_path(&m,&w,&p,&[[0.,0.,0.],[1.,0.,0.]],0.25).unwrap();let b=stroke_path(&m,&w,&p,&[[0.,0.,0.],[0.375,0.,0.],[1.,0.,0.]],0.25).unwrap();assert_eq!(a.2,5);assert_eq!(a.0.vertices,b.0.vertices);assert_ne!(a.0.vertices,m.vertices);}
