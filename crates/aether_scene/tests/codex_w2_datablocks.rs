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
