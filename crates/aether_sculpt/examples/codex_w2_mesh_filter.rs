#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face};
use aether_sculpt::mesh_filters_w2::{MeshFilter,mesh_filter_local};
fn main(){
 // Same cube coordinate order as bpy primitive; explicit indices rather than
 // infer masks from coordinates.
 let p=vec![[-1.,-1.,-1.],[-1.,-1.,1.],[-1.,1.,-1.],[-1.,1.,1.],[1.,-1.,-1.],[1.,-1.,1.],[1.,1.,-1.],[1.,1.,1.]];
 let f=vec![[0,1,3,2],[4,6,7,5],[0,4,5,1],[2,3,7,6],[0,2,6,4],[1,5,7,3]];
 let m=Mesh::new("cube",p,f.into_iter().map(|vertices|Face{vertices:vertices.to_vec(),smooth:false,material_index:0}).collect());
 let mut first=true;print!("{{");
 for (name,kind)in [("SCALE",MeshFilter::Scale),("INFLATE",MeshFilter::Inflate),("SPHERE",MeshFilter::Sphere),("SMOOTH",MeshFilter::Smooth)]{
 for it in [1,2]{let r=mesh_filter_local(&m,&(0..8).map(|i|i as f32/8.).collect::<Vec<_>>(),&[],kind,0.25,[true,false,true],it).unwrap();
 if !first{print!(",")}first=false;print!("\"{name}_{it}\":{:?}",r.vertices);}
 }
 println!("}}");
}