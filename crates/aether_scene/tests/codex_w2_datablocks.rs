use aether_scene::{Scene,TransactionManager,ModifierSpec,asset_catalog::AssetCatalog};
use aether_core::AetherError;
use aether_geometry::Mesh;
use aether_math::Transform;
#[test]
fn shared_data_and_stable_transactions(){
    let mut scene=Scene::new("Test");
    let a=scene.add_object("A",Mesh::create_box("Cube",[2.;3]),Transform::default());
    let linked=scene.duplicate_object(a,"Linked",true).unwrap();
    let single=scene.duplicate_object(a,"Copy",false).unwrap();
    let mesh_id=scene.objects[&a].mesh_id;
    assert_eq!(scene.mesh_users(mesh_id),2);
    assert_ne!(mesh_id,scene.objects[&single].mesh_id);
    let snap=serde_json::to_vec(&scene).unwrap();
    let result=scene.edit_shared_mesh(mesh_id,|m|{m.vertices[0][0]=42.;Err(AetherError::InvalidInput("abort".into()))});
    assert!(result.is_err());
    assert_eq!(snap,serde_json::to_vec(&scene).unwrap());
    assert!(scene.edit_shared_mesh(mesh_id,|m|{m.edges.push([1000,1001]);Ok(())}).is_err());
    assert_eq!(snap,serde_json::to_vec(&scene).unwrap());
    let before=scene.clone();
    let mut tx=TransactionManager::default();tx.begin("edit shared",&scene).unwrap();
    assert_eq!(scene.edit_shared_mesh(mesh_id,|m|{m.vertices[0][0]=42.;Ok(())}).unwrap(),2);
    assert_eq!(scene.objects[&a].source_mesh.vertices[0][0],42.);
    assert_eq!(scene.objects[&linked].source_mesh.vertices[0][0],42.);
    assert_ne!(scene.objects[&single].source_mesh.vertices[0][0],42.);
    scene.objects.get_mut(&a).unwrap().name="Renamed".into();
    let diff=tx.preview(&scene).unwrap();
    assert!(diff.entries.iter().any(|entry|entry.object_name=="Renamed"&&entry.change=="modified"&&entry.details.iter().any(|d|d.starts_with("name:"))&&entry.details.iter().any(|d|d.starts_with("source mesh"))));
    assert!(diff.entries.iter().any(|entry|entry.object_name=="Linked"&&entry.change=="modified"));
    assert_eq!(diff.entries.len(),2);
    tx.commit(&scene).unwrap();
    let edited=scene.clone();
    tx.begin("hold",&scene).unwrap();assert!(tx.undo(&scene).is_none());
    scene=tx.rollback().unwrap();
    scene=tx.undo(&scene).unwrap();
    assert_eq!(serde_json::to_vec(&before).unwrap(),serde_json::to_vec(&scene).unwrap());
    scene=tx.redo(&scene).unwrap();
    assert_eq!(serde_json::to_vec(&edited).unwrap(),serde_json::to_vec(&scene).unwrap());
    let own=scene.make_mesh_single_user(linked).unwrap();
    assert_ne!(own,mesh_id);
    assert_eq!(scene.mesh_users(mesh_id),1);
    scene.set_parent(linked,Some(a)).unwrap();
    assert!(scene.set_parent(a,Some(linked)).is_err());
    assert!(scene.remove_object_checked(a).is_err());
    scene.set_location("Renamed",[1.,2.,3.]).unwrap();
    scene.set_location("Linked",[2.,1.,0.]).unwrap();
    assert_eq!(scene.object_world_matrix(linked).unwrap().m[0][3],3.);
    let before=serde_json::to_vec(&scene).unwrap();
    assert!(scene.set_location("Linked",[f64::NAN,0.,0.]).is_err());
    assert_eq!(before,serde_json::to_vec(&scene).unwrap());
    scene.set_parent(linked,None).unwrap();
    scene.remove_object_checked(a).unwrap();
    assert_eq!(scene.mesh_users(mesh_id),0);
}
#[test]
fn same_modifier_count_diff_and_failed_id_allocation(){
    let mut s=Scene::new("Test");
    let a=s.add_object("Cube",Mesh::create_box("Cube",[1.;3]),Transform::default());
    let before=s.allocator.peek_next();
    assert!(s.add_bevel_modifier("Missing",0.1,1).is_err());
    assert_eq!(before,s.allocator.peek_next());
    s.add_bevel_modifier("Cube",0.1,1).unwrap();
    let old=s.clone();
    s.objects.get_mut(&a).unwrap().modifiers[0].spec=ModifierSpec::Bevel{width:0.2,segments:2,affect:"EDGES".into()};
    assert_eq!(old.diff(&s).entries.len(),1);
    assert!(old.diff(&s).entries[0].details[0].starts_with("modifiers:"));
}
#[test]
fn upstream_cdf_fixture_normalization_and_mutation(){
    let root=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../upstream/blender/tests/files/asset_library/blender_assets.cats.txt");
    let fixture=std::fs::read_to_string(root).unwrap();
    let (mut cat,errors)=AssetCatalog::parse_with_diagnostics(&fixture).unwrap();
    // Ground truth from asset_catalog_test.cc load_catalog / load_catalog_path_backslashes.
    let entry=|id:&str|cat.entries.get(id).unwrap().clone();
    assert_eq!(entry("df60e1f6-2259-475b-93d9-69a1b4a8db78").path,"character/Ellie/poselib");
    assert_eq!(entry("b06132f6-5687-4751-a6dd-392740eb3c46").path,"character/Ellie/poselib/white space");
    assert_eq!(entry("3376b94b-a28d-4d05-86c1-bf30b937130d").path,"character/Ellie/poselib/tailslash");
    assert_eq!(entry("a51e17ae-34fc-47d5-ba0f-64c2c9b771f7").path,"character/Ellie/backslashes");
    assert_eq!(entry("d7916a31-6ca9-4909-955f-182ca2b81fa3").simple_name,"");
    assert!(!cat.entries.contains_key("e34dd2c5-5d2e-4668-9794-1db5de2a4f71"));
    assert_eq!(errors.len(),1);
    assert!(AssetCatalog::parse(&fixture).is_err());
    let snapshot=cat.serialize();
    assert_eq!(AssetCatalog::parse(&snapshot).unwrap().entries,cat.entries);
    assert!(cat.move_subtree("character/Ellie","character/Ellie/new",false).is_err());
    let count=cat.find_by_prefix("character/Ellie").len();
    assert_eq!(cat.move_subtree("character/Ellie","archive/Ellie",false).unwrap(),count);
    assert_eq!(cat.find_by_prefix("archive/Ellie").len(),count);
    assert_eq!(cat.remove_subtree("archive/Ellie").unwrap(),count);
    assert!(cat.find_by_prefix("archive/Ellie").is_empty());
}

#[test]
fn first_loaded_catalog_service_roundtrip(){
    use aether_scene::asset_catalog::AssetCatalogService;
    let root=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../upstream/blender/tests/files/asset_library/blender_assets.cats.txt");
    let fixture=std::fs::read_to_string(root).unwrap();
    let (mut service,errors)=AssetCatalogService::parse(&fixture).unwrap();assert_eq!(errors.len(),1);
    let primary="79a4f887-ab60-4bd4-94da-d572e27d6aed";
    let path="character/Ru\u{17e}ena/poselib";
    assert_eq!(service.find_by_path(path).unwrap().uuid,primary);
    service.create("00000000-0000-0000-0000-000000000001",path).unwrap();
    assert_eq!(service.find_by_path(path).unwrap().uuid,primary);
    let (other,errors)=AssetCatalogService::parse(&service.serialize()).unwrap();assert!(errors.is_empty());
    assert_eq!(other.find_by_path(path).unwrap().uuid,primary);
    service.move_subtree(path,"Moved/Family",false).unwrap();
    assert_eq!(service.find_by_path("Moved/Family").unwrap().uuid,primary);
    assert_eq!(service.remove_subtree("Moved/Family").unwrap(),5);
}
#[test]
fn clearance_atomic_and_parent_space(){
    let mut scene=Scene::new("Clearance");
    let box_mesh=Mesh::create_box("Cube",[1.;3]);
    let p=scene.add_object("Parent",Mesh::new("Empty",vec![],vec![]),Transform{location:[0.;3],rotation_euler:[0.,0.,std::f64::consts::FRAC_PI_2],scale:[2.,1.,1.]});
    let a=scene.add_object("Moving",box_mesh.clone(),Transform::default());
    let b=scene.add_object("Fixed",box_mesh,Transform::default());
    scene.set_parent(a,Some(p)).unwrap();
    let snap=serde_json::to_vec(&scene).unwrap();
    assert!(scene.resolve_minimum_clearance("Moving","Fixed",f64::NAN,[1.,0.,0.],5).is_err());
    assert_eq!(snap,serde_json::to_vec(&scene).unwrap());
    assert!(scene.resolve_minimum_clearance("Moving","Moving",0.5,[1.,0.,0.],5).is_err());
    assert_eq!(snap,serde_json::to_vec(&scene).unwrap());
    let (_,distance)=scene.resolve_minimum_clearance("Moving","Fixed",0.3,[1.,0.2,0.],10).unwrap();
    assert!(distance>=0.3-1e-8);
    assert!(scene.object_world_matrix(a).unwrap().m[0][3]>1.2);
    assert_eq!(scene.object_world_matrix(b).unwrap().m[0][3],0.);
    let old=serde_json::to_vec(&scene.semantics).unwrap();
    assert!(scene.refresh_spatial_semantics_checked(-1.).is_err());
    assert_eq!(old,serde_json::to_vec(&scene.semantics).unwrap());
    scene.refresh_spatial_semantics_checked(0.01).unwrap();
}
#[test]
fn transactional_scene_file_and_bounded_checked_read(){
    let mut scene=Scene::new("File");
    let id=scene.add_object("Cube",Mesh::create_box("Cube",[2.;3]),Transform::default());
    let path=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../target/codex_w2_core/checked_scene_{}.json",std::process::id()));
    scene.validate_datablocks().unwrap();scene.save_json_atomic(&path).unwrap();
    assert!(Scene::load_json_checked(&path,64).is_err());
    let loaded=Scene::load_json_checked(&path,1_000_000).unwrap();
    assert_eq!(loaded.objects.len(),1);
    scene.set_location("Cube",[1.,2.,3.]).unwrap();
    scene.save_json_atomic(&path).unwrap();
    let loaded=Scene::load_json_checked(&path,1_000_000).unwrap();
    assert_eq!(loaded.objects[&id].transform.location,[1.,2.,3.]);
    scene.objects.get_mut(&id).unwrap().parent=Some(id);
    assert!(scene.validate_datablocks().is_err());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn metaball_bounds_and_negative_inputs(){
    use aether_scene::metaball::{MetaElement,MetaField,MetaShape};
    use aether_math::Mat4;
    let mut e=MetaElement{shape:MetaShape::Ball,transform:Mat4::IDENTITY,radius:1.,stiffness:2.,negative:false,expansion:[1.;3]};
    let field=MetaField::new(&[e.clone()],0.6).unwrap();
    assert_eq!(field.density([0.;3]).unwrap(),2.);
    assert_eq!(field.density([1.,0.,0.]).unwrap(),0.);
    assert!(field.surface(1e-12).is_err());
    let absent=MetaField::new(&[e.clone()],3.).unwrap();
    assert!(absent.surface(0.1).unwrap().vertices.is_empty());
    e.negative=true;
    let negative=MetaField::new(&[e.clone()],0.6).unwrap();
    assert_eq!(negative.density([0.;3]).unwrap(),-2.);
    assert!(negative.surface(0.1).unwrap().vertices.is_empty());
    e.radius=0.;assert!(MetaField::new(&[e],0.6).is_err());
}

#[test]
fn frame_demand_matrix_dependencies_and_spatial_cow(){
    use aether_scene::frame::{FrameRuntime,FrameDemand,FrameOptions,FrameKey,CopyLocation};
    use aether_math::{Ray,Vec3};
    use std::{sync::Arc,collections::BTreeSet};
    let mut scene=Scene::new("Demand");
    let p=scene.add_object("Parent",Mesh::new("empty",vec![],vec![]),Transform{location:[2.,0.,0.],..Default::default()});
    let b=scene.add_object("Child",Mesh::create_box("b",[2.;3]),Transform{location:[1.,0.,0.],..Default::default()});
    let c=scene.add_object("Targeted",Mesh::create_box("c",[2.;3]),Transform::default());
    scene.set_parent(b,Some(p)).unwrap();
    let options_from_json:FrameOptions=serde_json::from_value(serde_json::json!({"copy_location":{(c.0.to_string()):[{"target":b.0,"axes":[true,false,false],"invert":[false,false,false],"use_offset":false,"influence":1.0}]}})).unwrap();
    assert!(options_from_json.copy_location.contains_key(&c));
    assert!(serde_json::from_value::<FrameOptions>(serde_json::json!({"unknown":true})).is_err());
    let mut options=FrameOptions::default();
    options.copy_location.insert(c,vec![CopyLocation{target:b,axes:[true,false,false],invert:[false;3],use_offset:false,influence:1.}]);
    let mut rt=FrameRuntime::default();
    let empty=FrameDemand::default();
    assert_eq!(rt.evaluate_demand(&scene,&options,&empty,2).unwrap().len(),3);
    assert_eq!(rt.matrix(c).unwrap().m[0][3],3.);
    assert!(rt.world_mesh(b).is_none());
    let mut demand=FrameDemand{spatial_indexes:BTreeSet::from([b]),..Default::default()};
    let done=rt.evaluate_demand(&scene,&options,&demand,2).unwrap();
    assert_eq!(done.len(),3);
    let old=rt.world_mesh(b).unwrap().clone();
    let index=rt.spatial_index(b).unwrap().clone();
    let hit=index.raycast(Ray{origin:Vec3::new(3.,0.,5.),direction:Vec3::new(0.,0.,-1.)}).unwrap();
    assert!((hit.distance-4.).abs()<1e-10);
    assert!(rt.evaluate_demand(&scene,&options,&demand,2).unwrap().is_empty());
    assert!(Arc::ptr_eq(&index,rt.spatial_index(b).unwrap()));
    scene.objects.get_mut(&c).unwrap().source_mesh.vertices[0][0]=42.;
    assert!(rt.evaluate_demand(&scene,&options,&demand,2).unwrap().is_empty());
    scene.set_location("Parent",[4.,0.,0.]).unwrap();
    let changed=rt.evaluate_demand(&scene,&options,&demand,2).unwrap();
    assert!(changed.contains(&FrameKey::Matrix(c)));
    assert!(changed.contains(&FrameKey::World(b)));
    assert_eq!(rt.matrix(c).unwrap().m[0][3],5.);
    assert!(!Arc::ptr_eq(&index,rt.spatial_index(b).unwrap()));
    let updated=rt.spatial_index(b).unwrap().clone();
    demand.world_meshes.insert(c);
    rt.evaluate_demand(&scene,&options,&demand,2).unwrap();
    assert!(Arc::ptr_eq(&updated,rt.spatial_index(b).unwrap()));
    assert_eq!(rt.local_mesh(c).unwrap().vertices[0][0],42.);
    rt.evaluate_demand(&scene,&options,&empty,2).unwrap();
    assert!(rt.world_mesh(b).is_none());assert!(rt.spatial_index(b).is_none());assert!(!old.vertices.is_empty());
    let prev=rt.matrix(c).unwrap();
    let shared_id=scene.objects[&b].mesh_id;scene.objects.get_mut(&c).unwrap().mesh_id=shared_id;
    assert!(rt.evaluate_demand(&scene,&options,&demand,2).is_err());
    assert_eq!(rt.matrix(c).unwrap(),prev);
}

#[test]
fn join_checked_preserves_null_name_slot_and_rejects_unrepresentable_id_slot(){
    use aether_core::MaterialId;
    let mut s=Scene::new("join material");
    let a=s.add_object("A",Mesh::create_box("A",[1.;3]),Transform::default());
    let b=s.add_object("B",Mesh::create_box("B",[1.;3]),Transform::default());
    s.objects.get_mut(&a).unwrap().source_mesh.material_slots.push("Red".into());
    let name_only=s.clone();
    s.objects.get_mut(&a).unwrap().materials.push(MaterialId(100));
    let before=serde_json::to_vec(&s).unwrap();
    assert!(s.join_objects("A",&["B".into()]).is_err());
    assert_eq!(before,serde_json::to_vec(&s).unwrap());
    s=name_only;
    s.join_objects("A",&["B".into()]).unwrap();
    assert_eq!(s.objects[&a].source_mesh.material_slots,vec!["Red".to_string(),String::new()]);
    assert_eq!(s.objects[&a].source_mesh.faces[0].material_index,0);
    assert_eq!(s.objects[&a].source_mesh.faces[6].material_index,1);
    assert!(!s.objects.contains_key(&b));
}
#[test]
fn join_rejects_hierarchy_attr_conflict_and_invalid_shape_keys_atomically(){
    use aether_geometry::{CustomAttribute,AttributeValues,ShapeKey};
    let mut s=Scene::new("join checks");
    let a=s.add_object("A",Mesh::create_box("A",[1.;3]),Transform::default());
    let b=s.add_object("B",Mesh::create_box("B",[1.;3]),Transform::default());
    let c=s.add_object("C",Mesh::create_box("C",[1.;3]),Transform::default());
    s.set_parent(c,Some(b)).unwrap();
    let before=serde_json::to_vec(&s).unwrap();
    assert!(s.join_objects("A",&["B".into()]).is_err());assert_eq!(before,serde_json::to_vec(&s).unwrap());
    s.set_parent(c,None).unwrap();
    s.objects.get_mut(&a).unwrap().source_mesh.custom_attributes.push(CustomAttribute{name:"collision".into(),domain:"POINT".into(),values:AttributeValues::Float(vec![0.;8])});
    s.objects.get_mut(&b).unwrap().source_mesh.custom_attributes.push(CustomAttribute{name:"collision".into(),domain:"FACE".into(),values:AttributeValues::Int(vec![0;6])});
    let before=serde_json::to_vec(&s).unwrap();
    assert!(s.join_objects("A",&["B".into()]).is_err());assert_eq!(before,serde_json::to_vec(&s).unwrap());
    s.objects.get_mut(&b).unwrap().source_mesh.custom_attributes.clear();
    s.objects.get_mut(&b).unwrap().source_mesh.shape_keys.push(ShapeKey{name:"Morph".into(),value:1.,offsets:vec![[0.;3];7]});
    let before=serde_json::to_vec(&s).unwrap();
    assert!(s.join_objects("A",&["B".into()]).is_err());assert_eq!(before,serde_json::to_vec(&s).unwrap());
}
#[test]
fn apply_transform_multi_user_and_child_shear_fail_closed(){
    let mut s=Scene::new("apply");
    let a=s.add_object("A",Mesh::create_box("A",[1.;3]),Transform{location:[2.,1.,0.],scale:[2.,1.,1.],..Default::default()});
    let linked=s.duplicate_object(a,"Linked",true).unwrap();
    let before=serde_json::to_vec(&s).unwrap();
    assert!(s.apply_transform("A").is_err());assert_eq!(before,serde_json::to_vec(&s).unwrap());
    s.make_mesh_single_user(a).unwrap();
    let child=s.add_object("Child",Mesh::create_box("Child",[1.;3]),Transform{rotation_euler:[0.,0.,0.5],..Default::default()});
    s.set_parent(child,Some(a)).unwrap();
    let before=serde_json::to_vec(&s).unwrap();
    assert!(s.apply_transform("A").is_err());assert_eq!(before,serde_json::to_vec(&s).unwrap());
    s.objects.get_mut(&child).unwrap().transform.rotation_euler=[0.;3];
    let child_world=s.object_world_matrix(child).unwrap();
    let linked_before=s.objects[&linked].source_mesh.vertices.clone();
    s.apply_transform("A").unwrap();
    assert_eq!(s.objects[&a].transform,Transform::default());
    assert_eq!(s.object_world_matrix(child).unwrap(),child_world);
    assert_eq!(s.objects[&linked].source_mesh.vertices,linked_before);
    assert!(s.objects[&a].source_mesh.analytical_source.is_none());
}

#[test]
fn apply_transform_empty_supported_nonmesh_data_context_refused(){
    let mut scene=Scene::new("empty apply");
    let e=scene.add_object("Empty",Mesh::new("empty",vec![],vec![]),Transform{location:[2.,1.,3.],rotation_euler:[0.3,0.2,0.1],scale:[2.;3]});
    scene.objects.get_mut(&e).unwrap().object_type="EMPTY".into();
    scene.apply_transform("Empty").unwrap();assert_eq!(scene.objects[&e].transform,Transform::default());
    scene.objects.get_mut(&e).unwrap().object_type="CAMERA".into();
    scene.set_location("Empty",[1.,2.,3.]).unwrap();let before=serde_json::to_vec(&scene).unwrap();
    assert!(scene.apply_transform("Empty").is_err());assert_eq!(before,serde_json::to_vec(&scene).unwrap());
}

#[test]
fn join_material_index_presence_controls_null_source_remapping(){
    use aether_scene::join::JoinOptions;
    use std::collections::BTreeSet;
    let mut scene=Scene::new("presence");
    let a=scene.add_object("A",Mesh::create_box("A",[1.;3]),Transform::default());
    let b=scene.add_object("B",Mesh::create_box("B",[1.;3]),Transform::default());
    scene.objects.get_mut(&a).unwrap().source_mesh.material_slots.push("Red".into());
    let mut absent=scene.clone();
    absent.join_source_meshes_with_options("A",&["B".into()],&JoinOptions::default()).unwrap();
    assert_eq!(absent.objects[&a].source_mesh.faces[6].material_index,1);
    let mut explicit=scene.clone();
    let options=JoinOptions{material_index_present:BTreeSet::from([b])};
    explicit.join_source_meshes_with_options("A",&["B".into()],&options).unwrap();
    assert_eq!(explicit.objects[&a].source_mesh.faces[6].material_index,0);
    assert_eq!(explicit.objects[&a].source_mesh.material_slots,absent.objects[&a].source_mesh.material_slots);
    let mut invalid=scene.clone();
    invalid.objects.get_mut(&b).unwrap().source_mesh.faces[0].material_index=5;
    invalid.join_source_meshes_with_options("A",&["B".into()],&options).unwrap();
    assert_eq!(invalid.objects[&a].source_mesh.faces[6].material_index,5);
    let before=serde_json::to_vec(&scene).unwrap();
    assert!(scene.join_source_meshes_with_options("A",&["B".into()],&JoinOptions{material_index_present:BTreeSet::from([aether_core::ObjectId(999)])}).is_err());
    assert_eq!(before,serde_json::to_vec(&scene).unwrap());
}

#[test]
fn join_material_index_presence_follows_shared_source_datablock(){
    use aether_scene::join::JoinOptions;
    use std::collections::BTreeSet;
    let mut scene=Scene::new("presence shared");
    let a=scene.add_object("A",Mesh::create_box("A",[1.;3]),Transform::default());
    let b=scene.add_object("B",Mesh::create_box("B",[1.;3]),Transform::default());
    let c=scene.duplicate_object(b,"LinkedB",true).unwrap();
    scene.objects.get_mut(&a).unwrap().source_mesh.material_slots.push("Red".into());
    scene.join_source_meshes_with_options("A",&["B".into(),"LinkedB".into()],&JoinOptions{material_index_present:BTreeSet::from([c])}).unwrap();
    assert_eq!(scene.objects[&a].source_mesh.faces.len(),18);
    assert!(scene.objects[&a].source_mesh.faces.iter().all(|f|f.material_index==0));
}

#[test]
fn frame_document_keeps_world_and_rejects_bad_persisted_context(){
    use aether_scene::{frame_document::FrameDocument,frame::{FrameRuntime,FrameDemand,CollectionInstance,TransformKey,CopyLocation}};
    use aether_math::{Mat4,Vec3};
    let mut scene=Scene::new("Frame document");
    let p=scene.add_object("P",Mesh::create_box("P",[1.;3]),Transform{location:[2.,1.,0.],rotation_euler:[0.2,0.3,0.4],scale:[2.,1.,1.]});
    let q=scene.add_object("Q",Mesh::new("Q",vec![],vec![]),Transform{location:[-2.,1.,0.],rotation_euler:[-0.1,0.2,0.3],scale:[1.,1.5,0.8]});
    let c=scene.add_object("C",Mesh::create_box("C",[1.;3]),Transform{location:[1.,0.,0.],rotation_euler:[0.2,0.5,0.7],..Default::default()});
    scene.set_parent(c,Some(p)).unwrap();
    let mut doc=FrameDocument::new(scene);doc.options.parent_inverse.insert(c,Mat4::from_translation(Vec3::new(0.1,0.2,0.3)));
    let mut rt=FrameRuntime::default();rt.evaluate_demand(&doc.scene,&doc.options,&FrameDemand::default(),1).unwrap();let before=rt.matrix(c).unwrap();
    doc.apply_transform_keep_children(p).unwrap();rt.evaluate_demand(&doc.scene,&doc.options,&FrameDemand::default(),1).unwrap();
    assert!(before.m.iter().flatten().zip(rt.matrix(c).unwrap().m.iter().flatten()).all(|(a,b)|(a-b).abs()<1e-8));
    doc.reparent_keep_world(c,Some(q)).unwrap();rt.evaluate_demand(&doc.scene,&doc.options,&FrameDemand::default(),1).unwrap();
    assert!(before.m.iter().flatten().zip(rt.matrix(c).unwrap().m.iter().flatten()).all(|(a,b)|(a-b).abs()<1e-8));
    let before_blob=serde_json::to_vec(&doc).unwrap();
    assert!(doc.reparent_keep_world(q,Some(c)).is_err());assert_eq!(before_blob,serde_json::to_vec(&doc).unwrap());
    // Keyed active apply must not silently bake or rewrite animation.
    let keyed=doc.scene.objects[&q].transform;
    doc.options.tracks.insert(q,vec![TransformKey{frame:1.,transform:keyed}]);
    let before_blob=serde_json::to_vec(&doc).unwrap();assert!(doc.apply_transform_keep_children(q).is_err());assert_eq!(before_blob,serde_json::to_vec(&doc).unwrap());
    // Explicit cyclic collection options are rejected even if no root uses them.
    doc.options.collections.insert(q,CollectionInstance{members:vec![q],offset:[0.;3]});assert!(doc.validate().is_err());doc.options.collections.clear();
    doc.options.copy_location.insert(c,vec![CopyLocation{target:p,axes:[true,false,false],invert:[false;3],use_offset:false,influence:0.1}]);
    let path=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../target/codex_w2_core/frame_doc_test_{}.json",std::process::id()));
    doc.save_json_atomic(&path).unwrap();let first=std::fs::read(&path).unwrap();
    assert!(FrameDocument::load_json_checked(&path,64).is_err());
    let restored=FrameDocument::load_json_checked(&path,10_000_000).unwrap();
    assert_eq!(serde_json::to_vec(&restored).unwrap(),serde_json::to_vec(&doc).unwrap());
    doc.options.copy_location.get_mut(&c).unwrap()[0].target=c;
    assert!(doc.save_json_atomic(&path).is_err());assert_eq!(first,std::fs::read(&path).unwrap());
    std::fs::remove_file(path).unwrap();
}


#[test]
fn canonical_object_constraints_persist_edit_and_transaction_lifecycle(){
    use aether_scene::object_constraints::ObjectConstraintKind;
    use aether_core::{ConstraintId,ObjectId};
    fn edit(s:&mut Scene,o:ObjectId,id:ConstraintId,update:impl FnOnce(&mut aether_scene::object_constraints::ObjectConstraintRecord)){
        let mut c=s.constraints_for(o).unwrap().iter().find(|c|c.id==id).unwrap().clone();update(&mut c);s.replace_object_constraint(o,id,c).unwrap();
    }
    let mut s=Scene::new("Persistent constraints");let a=s.add_object("A",Mesh::create_box("A",[1.;3]),Transform{location:[1.,2.,3.],..Default::default()});let b=s.add_object("B",Mesh::create_box("B",[1.;3]),Transform{location:[4.,-2.,7.],..Default::default()});
    // Legacy JSON has no registry and round-trips with the same field set.
    let original=serde_json::to_value(&s).unwrap();assert!(original.get("object_constraints").is_none());let old:Scene=serde_json::from_value(original.clone()).unwrap();assert_eq!(original,serde_json::to_value(old).unwrap());
    let old=s.clone();let mut tx=TransactionManager::default();tx.begin("add canonical",&s).unwrap();let id=s.add_copy_location_constraint(a).unwrap();assert_eq!(s.constraints_for(a).unwrap().len(),1);assert_eq!(s.constraints_for(a).unwrap()[0].target(),None);assert_eq!(s.evaluated_object_world_matrix(a).unwrap(),s.object_world_matrix(a).unwrap());
    assert!(tx.preview(&s).unwrap().entries.iter().any(|e|e.details.iter().any(|d|d=="object constraints changed")));tx.commit(&s).unwrap();let with_add=s.clone();s=tx.undo(&s).unwrap();assert_eq!(serde_json::to_vec(&s).unwrap(),serde_json::to_vec(&old).unwrap());s=tx.redo(&s).unwrap();assert_eq!(serde_json::to_vec(&s).unwrap(),serde_json::to_vec(&with_add).unwrap());
    tx.begin("edit canonical",&s).unwrap();edit(&mut s,a,id,|c|{let ObjectConstraintKind::CopyLocation(settings)=&mut c.kind;settings.target=Some(b);c.influence=0.25;});assert!(tx.preview(&s).unwrap().entries.iter().any(|e|e.details.iter().any(|d|d=="object constraints changed")));tx.commit(&s).unwrap();
    assert_eq!(s.constraints_for(a).unwrap()[0].id,id);assert_eq!(s.object_world_matrix(a).unwrap().m[0][3],1.);assert_eq!(s.evaluated_object_world_matrix(a).unwrap().m[0][3],1.75);let world=s.evaluated_object_world_mesh(a).unwrap().0;assert_eq!(world.vertices[0][0],s.objects[&a].source_mesh.vertices[0][0]+1.75);
    let second=s.duplicate_object_constraint(a,id).unwrap();assert_ne!(id,second);assert_eq!(s.constraints_for(a).unwrap().iter().map(|c|c.id).collect::<Vec<_>>(),vec![id,second]);assert_eq!(s.constraints_for(a).unwrap()[1].name,"Copy Location.001");assert_eq!(s.constraints_for(a).unwrap()[1].target(),Some(b));
    let old=s.clone();assert!(s.move_object_constraint(a,second,0).unwrap());assert_eq!(s.constraints_for(a).unwrap()[0].id,second);assert!(!s.move_object_constraint(a,second,0).unwrap());let same=s.clone();assert!(!s.move_object_constraint(a,second,99).unwrap());assert_eq!(serde_json::to_vec(&same).unwrap(),serde_json::to_vec(&s).unwrap());assert!(old.diff(&s).entries.iter().any(|e|e.details.iter().any(|d|d=="object constraints changed")));
    let linked=s.duplicate_object(a,"LinkedConstraint",true).unwrap();let direct=s.duplicate_object(a,"DirectConstraint",false).unwrap();assert_eq!(s.objects[&a].mesh_id,s.objects[&linked].mesh_id);assert_ne!(s.objects[&a].mesh_id,s.objects[&direct].mesh_id);
    assert_ne!(s.constraints_for(a).unwrap()[0].id,s.constraints_for(linked).unwrap()[0].id);assert_ne!(s.constraints_for(direct).unwrap()[0].id,s.constraints_for(linked).unwrap()[0].id);let lid=s.constraints_for(linked).unwrap()[0].id;edit(&mut s,linked,lid,|c|c.influence=0.9);assert_eq!(s.constraints_for(a).unwrap()[0].influence,0.25);
    let before=serde_json::to_vec(&s).unwrap();let path=std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../target/codex_w2_core/constraints_test_{}.json",std::process::id()));s.save_json_atomic(&path).unwrap();let first=std::fs::read(&path).unwrap();let restored=Scene::load_json_checked(&path,10_000_000).unwrap();assert_eq!(before,serde_json::to_vec(&restored).unwrap());
    let mut invalid=s.clone();invalid.object_constraints.get_mut(&a).unwrap()[0].id=ConstraintId(a.0);assert!(invalid.save_json_atomic(&path).is_err());assert_eq!(first,std::fs::read(&path).unwrap());std::fs::remove_file(path).unwrap();
    let invalid={let mut v=serde_json::to_value(&s).unwrap();v["object_constraints"][a.0.to_string()][0]["influence"]=serde_json::json!(2.0);v};assert!(serde_json::from_value::<Scene>(invalid).is_err());
    s.remove_object_checked(b).unwrap();assert!(s.constraints_for(a).unwrap().iter().all(|c|c.target().is_none()));assert!(s.constraints_for(linked).unwrap().iter().all(|c|c.target().is_none()));assert!(s.constraints_for(direct).unwrap().iter().all(|c|c.target().is_none()));
    s.remove_object_constraint(a,second).unwrap();s.remove_object_constraint(a,id).unwrap();assert!(!s.object_constraints.contains_key(&a));s.validate_datablocks().unwrap();
}

#[test]
fn canonical_constraint_dependency_cache_and_atomic_invalid_graph(){
    use aether_scene::{object_constraints::ObjectConstraintKind,frame::{FrameRuntime,FrameOptions,FrameDemand,FrameKey,CopyLocation}};
    use std::sync::Arc;
    let mut s=Scene::new("Constraint graph");let owner=s.add_object("Owner",Mesh::create_box("o",[1.;3]),Transform::default());let target=s.add_object("Target",Mesh::create_box("t",[1.;3]),Transform{location:[1.,2.,3.],..Default::default()});let child=s.add_object("Child",Mesh::create_box("c",[1.;3]),Transform::default());let clean=s.add_object("Clean",Mesh::create_box("cl",[1.;3]),Transform::default());s.set_parent(child,Some(owner)).unwrap();
    let id=s.add_copy_location_constraint_with_target(owner,Some(target)).unwrap();let mut rt=FrameRuntime::default();let demand=FrameDemand::all(&s);rt.evaluate_demand(&s,&FrameOptions::default(),&demand,2).unwrap();let before=rt.world_mesh(owner).unwrap().clone();let clean_arc=rt.world_mesh(clean).unwrap().clone();let child_arc=rt.world_mesh(child).unwrap().clone();
    s.set_location("Target",[3.,2.,4.]).unwrap();let done=rt.evaluate_demand(&s,&FrameOptions::default(),&demand,2).unwrap();assert!(done.contains(&FrameKey::Matrix(owner))&&done.contains(&FrameKey::Matrix(child)));assert!(!Arc::ptr_eq(&before,rt.world_mesh(owner).unwrap()));assert!(!Arc::ptr_eq(&child_arc,rt.world_mesh(child).unwrap()));assert!(Arc::ptr_eq(&clean_arc,rt.world_mesh(clean).unwrap()));assert!(rt.evaluate_demand(&s,&FrameOptions::default(),&demand,2).unwrap().is_empty());
    s.refresh_spatial_semantics_checked(0.001).unwrap();
    assert!(s.semantics.relations.iter().any(|r|r.from==owner&&r.to==clean&&r.relation==aether_semantics::SemanticRelationKind::Above));
    let before=serde_json::to_vec(&s).unwrap();let mut invalid=s.constraints_for(owner).unwrap()[0].clone();let ObjectConstraintKind::CopyLocation(c)=&mut invalid.kind;c.target=Some(child);assert!(s.replace_object_constraint(owner,id,invalid.clone()).is_err());assert_eq!(before,serde_json::to_vec(&s).unwrap());assert!(s.set_parent(target,Some(owner)).is_err());assert_eq!(before,serde_json::to_vec(&s).unwrap());
    let mut options=FrameOptions::default();options.copy_location.insert(owner,vec![CopyLocation{target,axes:[true;3],invert:[false;3],use_offset:false,influence:1.}]);let owner_arc=rt.world_mesh(owner).unwrap().clone();assert!(rt.evaluate_demand(&s,&options,&demand,2).is_err());assert!(Arc::ptr_eq(&owner_arc,rt.world_mesh(owner).unwrap()));
    assert!(s.apply_transform("Owner").is_err());assert!(s.join_source_meshes("Owner",&["Clean".into()]).is_err());assert_eq!(before,serde_json::to_vec(&s).unwrap());
    // Actual self-target clears the reference; disabled cyclic target is retained
    // but re-enabling a native dependency cycle is an atomic explicit refusal.
    invalid.mute=true;s.replace_object_constraint(owner,id,invalid.clone()).unwrap();assert_eq!(s.constraints_for(owner).unwrap()[0].target(),Some(child));invalid.mute=false;let before=serde_json::to_vec(&s).unwrap();assert!(s.replace_object_constraint(owner,id,invalid).is_err());assert_eq!(before,serde_json::to_vec(&s).unwrap());
    let mut own=s.constraints_for(owner).unwrap()[0].clone();let ObjectConstraintKind::CopyLocation(c)=&mut own.kind;c.target=Some(owner);let out=s.replace_object_constraint(owner,id,own).unwrap();assert!(!out.target_applied&&out.record.target().is_none());assert!(!s.has_effective_object_constraints_in_ancestry(child).unwrap());
}
