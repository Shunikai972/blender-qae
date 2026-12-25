use aether_io::vdb_dense::{read_point_data_grid,read_sparse_grid,write_sparse_archive_with_points,PointDataBudget,SparseArchiveGrid,SparseEncoding};
use std::{path::Path,fs};
use serde_json::json;
fn main()->Result<(),Box<dyn std::error::Error>>{
 let dir=std::env::args().nth(1).ok_or("dir")?;let d=Path::new(&dir);let orig=d.join("original/liquid_cache/data");let output=d.join("native");fs::create_dir(&output)?;
 let mut report=vec![];
 for frame in 1..=6{
  let filename=format!("fluid_data_{frame:04}.vdb");let b=fs::read(orig.join(&filename))?;
  let points=read_point_data_grid(&b,"particles",PointDataBudget::default())?;
  let vel=read_sparse_grid::<3>(&b,"velocity").ok_or("velocity")?;
  let data=write_sparse_archive_with_points(&[SparseArchiveGrid::Vec3s("velocity",&vel)],&[("particles",&points)],SparseEncoding::Raw)?;
  assert_ne!(b,data);let again=read_point_data_grid(&data,"particles",Default::default())?;let vagain=read_sparse_grid::<3>(&data,"velocity").ok_or("native velocity")?;
  let p=points.iter_points().map(|p|json!([p.voxel,p.local_offset.map(f32::to_bits)])).collect::<Vec<_>>();
  let q=again.iter_points().map(|p|json!([p.voxel,p.local_offset.map(f32::to_bits)])).collect::<Vec<_>>();
  assert_eq!(p,q);assert_eq!(points.index_to_world(),again.index_to_world());
  for a in points.columns(){use aether_io::vdb_dense::PointAttributeValues::*;let b=again.attribute(&a.name).unwrap();match (&a.values,&b.values){(Vec3f(x),Vec3f(y))=>assert_eq!(x.iter().map(|p|p.map(f32::to_bits)).collect::<Vec<_>>(),y.iter().map(|p|p.map(f32::to_bits)).collect::<Vec<_>>()),(I32(x),I32(y))=>assert_eq!(x,y),_=>panic!("attribute type")}}
  assert_eq!(vel.active_regions().map(|(p,s,v)|(p,s,v.map(f32::to_bits))).collect::<Vec<_>>(),vagain.active_regions().map(|(p,s,v)|(p,s,v.map(f32::to_bits))).collect::<Vec<_>>());
  for x in 0..16{for y in 0..16{for z in 0..16{let (a,on)=vel.sample([x,y,z]);let (b,b_on)=vagain.sample([x,y,z]);assert_eq!((a.map(f32::to_bits),on),(b.map(f32::to_bits),b_on));}}}
  for key in ["file_base_resolution","file_voxel_size"]{
   assert_eq!(points.metadata().get(key),again.metadata().get(key));
   assert_eq!(vel.metadata.get(key),vagain.metadata.get(key));assert!(again.metadata().contains_key(key));
  }
  for key in ["file_bbox_max","file_bbox_min","file_mem_bytes","file_voxel_count"]{
    assert!(!again.metadata().contains_key(key)&&!vagain.metadata.contains_key(key));
  }
  fs::write(output.join(&filename),data)?;
  report.push(json!({"frame":frame,"point_count":again.point_count(),"point_leaves":again.leaves().len(),"velocity_active":vagain.active_regions().count()}));
  if frame==1{
   assert!(write_sparse_archive_with_points(&[SparseArchiveGrid::Vec3s("velocity",&vel)],&[("velocity",&points)],SparseEncoding::Raw).is_err());
  }
 }
 fs::write(d.join("native_source.json"),serde_json::to_string_pretty(&json!(report))?)?;Ok(())
}
