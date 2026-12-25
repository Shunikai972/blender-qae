#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face,TopologyGraph};
use aether_bmesh::modal_w2::knife_plane;
fn main(){let m=Mesh::new("U",vec![[0.,0.,0.],[4.,0.,0.],[4.,4.,0.],[3.,4.,0.],[3.,1.,0.],[1.,1.,0.],[1.,4.,0.],[0.,4.,0.]],vec![Face{vertices:(0..8).collect(),material_index:0,smooth:true}]);
 let r=knife_plane(&m,[0.,2.,0.],[0.,1.,0.],1e-8).unwrap();
 println!("{{\"p\":{:?},\"f\":{:?},\"area\":{},\"euler\":{}}}",r.mesh.vertices,r.mesh.faces.iter().map(|f|&f.vertices).collect::<Vec<_>>(),r.mesh.polygon_area_sum(),TopologyGraph::from_mesh(&r.mesh).euler_characteristic);
}