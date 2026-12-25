use aether_io::{alembic_seq::{inspect_ogawa,OgawaTimeSelect},ogawa_scene::{OgawaSampling,export_ogawa_hierarchy_timed,OgawaMeshNode}};
use aether_geometry::Mesh;
use serde_json::json;
use std::{path::Path,fs};
fn basis(m:[f64;16])->Vec<[f64;3]>{
 [[0.,0.,0.],[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]].into_iter().map(|[x,y,z]|{let p=[x,z,-y,1.];let a:[f64;3]=std::array::from_fn(|j|(0..4).map(|k|p[k]*m[k*4+j]).sum());[a[0],-a[2],a[1]]}).collect()
}
fn main()->Result<(),Box<dyn std::error::Error>>{
 let dir=std::env::args().nth(1).ok_or("dir")?;let d=Path::new(&dir);
 let root=Path::new(env!("CARGO_MANIFEST_DIR")).join("../../upstream/blender/tests/files/alembic");
 let abe=fs::read(root.join("T52022-inheritance.abc"))?;let ix=inspect_ogawa(&abe)?;
 let mut inherit=Vec::new();for path in ["/locator1","/locator1/locator2","/locator1/locator2/locatorShape2"]{inherit.push(basis(ix.world_xform_at(path,1./24.,OgawaTimeSelect::Nearest)?));}
 let p1=root.join("cube-rotating1.abc");let p2=root.join("animated/cube-rotating1.abc");
 let b=fs::read(if p1.exists(){p1}else{p2})?;let ix=inspect_ogawa(&b)?;
 let rotation=(1..=10).map(|f|Ok(basis(ix.world_xform_at("/Cube",f as f64/24.,OgawaTimeSelect::Nearest)?))).collect::<Result<Vec<_>,aether_core::AetherError>>()?;
 let frames=[Mesh::create_box("Box",[1.;3]),Mesh::create_box("Box",[1.;3]),Mesh::create_box("Box",[1.;3]),Mesh::create_box("Box",[1.;3])];
 let matrices:Vec<[f64;16]>=(0..4).map(|i|[1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.,0.,i as f64,0.,0.,1.]).collect();
 let objs=[OgawaMeshNode{name:"Timed",parent:None,meshes:&frames,local_abc:&matrices}];
 let mut samples=serde_json::Map::new();
 for (name,t) in [("acyclic",OgawaSampling::Acyclic{times:&[0.,0.125,0.5,1.25]}),("cyclic",OgawaSampling::Cyclic{first_cycle:&[0.,0.125],period:0.5})]{
  let b=export_ogawa_hierarchy_timed(&objs,&Default::default(),24.,t)?;let ix=inspect_ogawa(&b)?;
  let t=(0..4).map(|i|ix.clocks[1].seconds(i).ok_or("time")).collect::<Result<Vec<_>,_>>()?;
  fs::write(d.join(format!("{name}.abc")),b)?;samples.insert(name.into(),json!(t));
 }
 fs::write(d.join("native.json"),serde_json::to_string_pretty(&json!({"inherit":inherit,"rotations":rotation,"times":samples}))?)?;Ok(())
}
