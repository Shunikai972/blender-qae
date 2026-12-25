#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face,TopologyGraph};
use aether_sculpt::dyntopo_w2::*;
fn main(){let m=Mesh::new("p",vec![[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.]],vec![Face{vertices:vec![0,1,2],smooth:false,material_index:0},Face{vertices:vec![0,2,3],smooth:false,material_index:0}]);
 let d=adaptive_detail(&m,&[0.,0.,1.,1.],DetailOptions{center:[0.5,0.5,0.],radius:2.,edge_length:0.6,passes:1,collapse:false,symmetry:[false;3]}).unwrap();
 let g=TopologyGraph::from_mesh(&d.mesh);
 println!("{{\"p\":{:?},\"f\":{:?},\"mask\":{:?},\"area\":{},\"euler\":{},\"splits\":{}}}",d.mesh.vertices,d.mesh.faces.iter().map(|f|&f.vertices).collect::<Vec<_>>(),d.mask,d.mesh.surface_area(),g.euler_characteristic,d.splits);
}