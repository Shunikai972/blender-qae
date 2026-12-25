use aether_io::{alembic_seq::inspect_ogawa,ogawa_scene::{OgawaMeshNode,OgawaMeshExtras,OgawaSubdTags,export_ogawa_hierarchy_with_extras}};
use aether_geometry::Mesh;
#[test]
fn subd_crease_chain_corner_holes_and_invalid_indices(){
 let meshes=[Mesh::create_box("SubD",[1.;3])];
 let mut tags=OgawaSubdTags{crease_indices:vec![0,1,2],crease_lengths:vec![3],crease_sharpnesses:vec![2.5],corner_indices:vec![4],corner_sharpnesses:vec![5.625],holes:vec![0,1]};
 let mut extra=OgawaMeshExtras::default();extra.subdivision_cage=true;extra.subd_tags=vec![tags.clone()];
 let mut attrs=std::collections::BTreeMap::new();attrs.insert(0,extra);let nodes=[OgawaMeshNode{name:"SubD",parent:None,meshes:&meshes,local_abc:&[]}];
 let b=export_ogawa_hierarchy_with_extras(&nodes,&attrs,24.,1).unwrap();let ix=inspect_ogawa(&b).unwrap();
 let p=ix.objects.iter().find(|o|o.metadata.contains("schema=AbcGeom_SubD_v1")).unwrap();
 assert_eq!(p.subd_tag_sample(0).unwrap().unwrap(),tags);
 tags.crease_lengths[0]=4;assert!(!tags.compatible_with(&meshes[0]));
 attrs.get_mut(&0).unwrap().subd_tags=vec![tags];assert!(export_ogawa_hierarchy_with_extras(&nodes,&attrs,24.,1).is_err());
}
