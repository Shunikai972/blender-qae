#![forbid(unsafe_code)]
use aether_io::{alembic_seq::inspect_ogawa,ogawa_scene::{OgawaMeshNode,OgawaMeshExtras,OgawaFaceSet,export_ogawa_hierarchy_with_extras}};
use aether_geometry::{Mesh,Face};
use std::collections::BTreeMap;
#[test]
fn face_sets_animated_and_exclusive_strict_validation(){
 let mesh=Mesh::new("Patch",vec![[0.,0.,0.],[1.,0.,0.],[1.,1.,0.],[0.,1.,0.]],vec![Face{vertices:vec![0,1,2],smooth:false,material_index:0},Face{vertices:vec![0,2,3],smooth:false,material_index:1}]);
 let seq=[mesh.clone(),mesh];let nodes=[OgawaMeshNode{name:"Patch",parent:None,meshes:&seq,local_abc:&[]}];
 let mut e=OgawaMeshExtras::default();e.face_sets.insert("Ruby".into(),OgawaFaceSet{samples:vec![vec![0],vec![1]],exclusive:true});e.face_sets.insert("Azure".into(),OgawaFaceSet{samples:vec![vec![1],vec![0]],exclusive:true});
 let mut extras=BTreeMap::new();extras.insert(0,e);let write=|e:&BTreeMap<usize,OgawaMeshExtras>|export_ogawa_hierarchy_with_extras(&nodes,e,24.,1);
 let b=write(&extras).unwrap();let ix=inspect_ogawa(&b).unwrap();
 let p=&ix.objects.iter().find(|o|o.metadata.contains("schema=AbcGeom_PolyMesh_v1")).unwrap().path;
 for i in 0..2{let fs=ix.face_sets_sample(p,i).unwrap();assert_eq!(fs["Ruby"].faces,[i as i32]);assert_eq!(fs["Azure"].faces,[1-i as i32]);assert!(fs["Ruby"].exclusive);}
 for invalid in [vec![0,0],vec![1,0],vec![2],vec![-1],vec![0,1]]{extras.get_mut(&0).unwrap().face_sets.get_mut("Ruby").unwrap().samples[0]=invalid;assert!(write(&extras).is_err());}
}
