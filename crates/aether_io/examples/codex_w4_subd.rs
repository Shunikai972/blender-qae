use aether_io::{alembic_seq::inspect_ogawa,ogawa_scene::{OgawaMeshNode,OgawaMeshExtras,OgawaSubdTags,export_ogawa_hierarchy_with_extras}};
use aether_geometry::{Mesh,Face};
use serde_json::json;
use std::{path::Path,fs};
fn as_json(t:&OgawaSubdTags)->serde_json::Value{json!({"crease_indices":t.crease_indices,"crease_lengths":t.crease_lengths,"crease_sharpnesses":t.crease_sharpnesses,"corner_indices":t.corner_indices,"corner_sharpnesses":t.corner_sharpnesses,"holes":t.holes})}
fn main()->Result<(),Box<dyn std::error::Error>>{
 let dir=std::env::args().nth(1).ok_or("dir")?;let d=Path::new(&dir);
 let b=fs::read(d.join("reference.abc"))?;let ix=inspect_ogawa(&b)?;
 let source=ix.objects.iter().find(|o|o.metadata.contains("schema=AbcGeom_SubD_v1")).ok_or("reference shape")?;
 let tags=source.subd_tag_sample(0)?.ok_or("reference tags")?;
 let mesh=Mesh::new("TagPatch",vec![[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.]],vec![Face{vertices:vec![0,1,2],smooth:false,material_index:0},Face{vertices:vec![0,2,3],smooth:false,material_index:0}]);
 assert!(tags.compatible_with(&mesh));assert!(!tags.crease_indices.is_empty()&&!tags.corner_indices.is_empty());
 let own=OgawaSubdTags{crease_indices:vec![0,1,0,2],crease_lengths:vec![2,2],crease_sharpnesses:vec![2.5,0.625],corner_indices:vec![3],corner_sharpnesses:vec![5.625],holes:vec![0]};
 let own_json=as_json(&own);let mut extra=OgawaMeshExtras::default();extra.subdivision_cage=true;extra.subd_tags=vec![own];
 let mut extras=std::collections::BTreeMap::new();extras.insert(0,extra);let seq=[mesh];
 let b=export_ogawa_hierarchy_with_extras(&[OgawaMeshNode{name:"TagPatch",parent:None,meshes:&seq,local_abc:&[]}],&extras,24.,1)?;
 fs::write(d.join("native.abc"),&b)?;let ix=inspect_ogawa(&b)?;
 let obj=ix.objects.iter().find(|o|o.metadata.contains("schema=AbcGeom_SubD_v1")).ok_or("native shape")?;
 let output=obj.subd_tag_sample(0)?.ok_or("native tags")?;assert_eq!(as_json(&output),own_json);
 fs::write(d.join("native.json"),serde_json::to_string_pretty(&json!({"reference_path":source.path,"native_path":obj.path,"reference":as_json(&tags),"native":own_json}))?)?;Ok(())
}
