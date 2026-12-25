use aether_io::vdb_dense::{read_point_data_grid,PointDataBudget,PointAttributeValues};
use aether_io::parse_vdb_header;
use serde_json::json;
use std::{path::Path,fs};
fn main()->Result<(),Box<dyn std::error::Error>>{
 let dir=std::env::args().nth(1).ok_or("dir")?;let d=Path::new(&dir);let mut out=serde_json::Map::new();
 for mode in ["NONE","ZIP","BLOSC"]{for depth in ["32","16","8"]{for f in 1..=2{
  let id=format!("{mode}_{depth}_{f}");let file=d.join(format!("{mode}_{depth}/liquid_cache/data/fluid_data_{f:04}.vdb"));
  let b=fs::read(file)?;
  let t=read_point_data_grid(&b,"particles",PointDataBudget::default())?;
  let PointAttributeValues::I32(flags)=&t.attribute("U").ok_or("U attr")?.values else{return Err("U type".into())};
  let PointAttributeValues::Vec3f(vel)=&t.attribute("particles_velocity").ok_or("velocity")?.values else{return Err("velocity type".into())};
  let points=t.iter_points().map(|p|json!({"position":p.index_position,"world":p.world_position,"voxel":p.voxel,"offset":p.local_offset.map(|x|x as f64),"flag":flags[p.column_index],"velocity":vel[p.column_index].map(|x|x as f64)})).collect::<Vec<_>>();
  let mut active=vec![];
  for l in t.leaves(){for i in 0..512{if l.active_mask[i/8]&(1<<(i%8))!=0{
    let p:[i32;3]=std::array::from_fn(|j|l.origin[j]+((i>>(3*(2-j)))&7) as i32);
    active.push(json!([p,l.offsets[i]]));
  }}}
  let cols=t.columns().iter().map(|c|json!([c.name,c.value_type,c.codec])).collect::<Vec<_>>();
  assert_eq!(points.len(),t.point_count());
  if mode=="NONE"&&depth=="32"&&f==1{
    for budget in [PointDataBudget{max_points:t.point_count()-1,..Default::default()},PointDataBudget{max_leaf_blocks:t.leaves().len()-1,..Default::default()},PointDataBudget{max_attribute_bytes:1,..Default::default()}]{assert!(read_point_data_grid(&b,"particles",budget).is_err());}
    assert!(read_point_data_grid(&b,"missing",Default::default()).is_err());
    let h=parse_vdb_header(&b)?;let g=h.grids.iter().find(|g|g.name=="particles").ok_or("missing point grid")?;
    let block=g.block_pos as usize;let mut broken=b.clone();broken[block]=0;broken[block+1]=0;
    assert!(read_point_data_grid(&broken,"particles",Default::default()).is_err());
    let mut broken=b.clone();let pass0=block+2;broken[pass0]=0;broken[pass0+1]=0;
    assert!(read_point_data_grid(&broken,"particles",Default::default()).is_err());
    let mut broken=b.clone();let descriptor=block+2+t.leaves().len()*2;
    broken[descriptor]=255;assert!(read_point_data_grid(&broken,"particles",Default::default()).is_err());
    let mut broken=b.clone();let end=g.end_pos as usize;broken.truncate(end-1);assert!(read_point_data_grid(&broken,"particles",Default::default()).is_err());
  }
  out.insert(id,json!({"count":t.point_count(),"leaves":t.leaves().len(),"active":active,"columns":cols,"points":points,"matrix":t.index_to_world(),"compression":t.compression(),"half_tag":t.is_half_tag()}));
 }}}
 fs::write(d.join("native.json"),serde_json::to_string(&json!(out))?)?;Ok(())
}
