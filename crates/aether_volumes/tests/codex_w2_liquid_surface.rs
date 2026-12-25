use aether_volumes::mac::{MacGrid,FlipLiquid,LiquidParticle};
use aether_geometry::TopologyGraph;
#[test]
fn bounded_reseed_and_padded_marker_surface(){
 let g=MacGrid::new([8,8,8],0.25).unwrap();let mut f=FlipLiquid::new(g);
 for i in 0..10{f.add_particle(LiquidParticle{position:[0.78,0.82,0.9],velocity:[0.;3],id:i}).unwrap();}
 f.add_particle(LiquidParticle{position:[1.02,0.82,0.9],velocity:[0.;3],id:10}).unwrap();
 let mut same=f.clone();let r=f.reseed_markers(4,6,17).unwrap();same.reseed_markers(4,6,17).unwrap();
 assert_eq!(r.before,11);assert_eq!(r.after,10);assert_eq!(r.added,3);assert_eq!(r.removed,4);
 assert!(f.particles.iter().zip(same.particles).all(|(a,b)|a.id==b.id&&a.position==b.position));
 let sdf=f.marker_sdf(0.20).unwrap();let m=sdf.extract_surface_nets("Liquid",0.);
 assert!(!m.vertices.is_empty()&&!m.faces.is_empty());assert!(TopologyGraph::from_mesh(&m).is_watertight_manifold());
}
