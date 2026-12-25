use aether_io::vdb_dense::*;
use std::{path::Path,fs};
use serde_json::json;
const Q:[[i32;3];4]=[[-12,2,3],[-13,2,3],[4097,4097,4097],[0,0,0]];
fn measure64<const N:usize>(g:&SparseGrid<N,f64>)->serde_json::Value{json!({"background":g.background.to_vec(),"samples":Q.map(|p|{let (v,on)=g.sample(p);json!([v.to_vec(),on])})})}
fn measure32(g:&SparseGrid<3,i32>)->serde_json::Value{json!({"background":g.background.to_vec(),"samples":Q.map(|p|{let (v,on)=g.sample(p);json!([v,on])})})}
fn main()->Result<(),Box<dyn std::error::Error>>{
 let dir=std::env::args().nth(1).ok_or("dir")?;let d=Path::new(&dir);let b=fs::read(d.join("reference.vdb"))?;
 let a=read_sparse_f64::<1>(&b,"double").ok_or("double")?;
 let v=read_sparse_f64::<3>(&b,"vec3d").ok_or("vec3d")?;
 let i=read_sparse_vec3i(&b,"vec3i").ok_or("vec3i")?;
 let h=read_sparse_f64::<1>(&b,"double_half").ok_or("double half")?;
 let vh=read_sparse_f64::<3>(&b,"vec3d_half").ok_or("vec3d half")?;
 assert_eq!(a.sample([-12,2,3]).0,[9007199254740996.]);assert_eq!(v.sample([-12,2,3]).0,[9007199254740996.,-std::f64::consts::PI,1e-100]);assert_eq!(i.sample([-12,2,3]).0,[i32::MAX,i32::MIN,16777217]);
 let m=a.index_to_world;
 let mut h2=SparseGrid::from_double_background([0.33333],m)?;
 let mut vh2=SparseGrid::from_double_background([0.33333,-0.2,0.125],m)?;
 h2.set_double_voxel([-12,2,3],[4.1273],true)?;h2.set_double_voxel([-13,2,3],[-0.000000091],false)?;
 vh2.set_double_voxel([-12,2,3],[4.1273,0.33333,-0.000000091],true)?;vh2.set_double_voxel([-13,2,3],[-0.000000091,0.33333,4.1273],false)?;
 for (name,enc) in [("raw",SparseEncoding::Raw),("zipmask",SparseEncoding::ZipActive)]{
   let b=write_sparse_archive(&[SparseArchiveGrid::Double("double",&a),SparseArchiveGrid::Vec3d("vec3d",&v),SparseArchiveGrid::Vec3i("vec3i",&i),SparseArchiveGrid::DoubleHalf("double_half",&h2),SparseArchiveGrid::Vec3dHalf("vec3d_half",&vh2)],enc)?;fs::write(d.join(format!("{name}.vdb")),b)?;
 }
 fs::write(d.join("native.json"),serde_json::to_string_pretty(&json!({"double":measure64(&a),"vec3d":measure64(&v),"vec3i":measure32(&i),"double_half":measure64(&h),"vec3d_half":measure64(&vh)}))?)?;Ok(())
}
