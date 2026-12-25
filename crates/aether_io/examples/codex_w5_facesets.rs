use aether_io::{alembic_seq::{inspect_ogawa,OgawaFaceSetSample},ogawa_scene::{OgawaMeshNode,OgawaMeshExtras,OgawaFaceSet,export_ogawa_hierarchy_with_extras}};
use aether_geometry::{Mesh,Face};
use serde_json::json;
use std::{path::Path,fs,collections::BTreeMap};
fn measure(sets:&BTreeMap<String,OgawaFaceSetSample>)->serde_json::Value{json!(sets.iter().map(|(k,v)|(k.clone(),json!({"faces":v.faces,"exclusive":v.exclusive,"bounds":v.bounds}))).collect::<serde_json::Map<String,serde_json::Value>>())}
fn main()->Result<(),Box<dyn std::error::Error>>{
 let dir=std::env::args().nth(1).ok_or("dir")?;let d=Path::new(&dir);
 let b=fs::read(d.join("reference.abc"))?;let ix=inspect_ogawa(&b)?;
 let source=ix.objects.iter().find(|o|o.metadata.contains("schema=AbcGeom_PolyMesh_v1")).ok_or("reference shape")?;
 let sets=ix.face_sets_sample(&source.path,0)?;assert_eq!(sets["Ruby"].faces,[0]);assert_eq!(sets["Azure"].faces,[1]);
 let mesh=Mesh::new("Patch",vec![[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.]],vec![Face{vertices:vec![0,1,2],smooth:false,material_index:0},Face{vertices:vec![0,2,3],smooth:false,material_index:1}]);
 let seq=[mesh.clone(),mesh];let mut extras=BTreeMap::new();let mut e=OgawaMeshExtras::default();
 e.face_sets.insert("Ruby".into(),OgawaFaceSet{samples:vec![vec![0],vec![1]],exclusive:true});
 e.face_sets.insert("Azure".into(),OgawaFaceSet{samples:vec![vec![1],vec![0]],exclusive:true});
 extras.insert(0,e);let nodes=[OgawaMeshNode{name:"Patch",parent:None,meshes:&seq,local_abc:&[]}];
 let data=export_ogawa_hierarchy_with_extras(&nodes,&extras,24.,1)?;
 fs::write(d.join("native.abc"),&data)?;
 let nat=inspect_ogawa(&data)?;let path=nat.objects.iter().find(|o|o.metadata.contains("schema=AbcGeom_PolyMesh_v1")).ok_or("native shape")?.path.clone();
 let frames=(0..2).map(|i|nat.face_sets_sample(&path,i).map(|s|measure(&s))).collect::<Result<Vec<_>,_>>()?;
 // Exclusive sets cannot overlap when writing.
 extras.get_mut(&0).unwrap().face_sets.get_mut("Ruby").unwrap().samples[0]=vec![0,1];
 assert!(export_ogawa_hierarchy_with_extras(&nodes,&extras,24.,1).is_err());
 fs::write(d.join("native.json"),serde_json::to_string_pretty(&json!({"reference_path":source.path,"native_path":path,"reference":measure(&sets),"frames":frames}))?)?;Ok(())
}
