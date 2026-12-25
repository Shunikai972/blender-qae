use aether_scene::{Scene,ModifierSpec,join::JoinOptions};
use aether_geometry::Mesh;
use aether_math::Transform;
use aether_core::MaterialId;
use serde::Deserialize;
use serde_json::json;
use std::io::Read;
#[derive(Deserialize)]
struct Job{parent_a:Transform,parent_b:Transform,active:Transform,other:Transform,active_mesh:Mesh,other_mesh:Mesh,id_mode:bool,active_material_index_present:bool,other_material_index_present:bool}
#[derive(Deserialize)]
struct ApplyJob{mesh:Mesh,active:Transform,child:Transform}
fn apply_example(input:&str){
    let mut j:ApplyJob=serde_json::from_str(input).unwrap();j.mesh.recompute_normals();
    let mut s=Scene::new("Apply");
    let a=s.add_object("Active",j.mesh,j.active);
    let b=s.add_object("Child",Mesh::new("Empty",vec![],vec![]),j.child);s.objects.get_mut(&b).unwrap().object_type="EMPTY".into();
    s.set_parent(b,Some(a)).unwrap();
    let before=s.object_world_matrix(b).unwrap();
    s.apply_transform("Active").unwrap();
    let active=&s.objects[&a];
    println!("{}",json!({"vertices":active.source_mesh.vertices,"shape_keys":active.source_mesh.shape_keys,"transform":active.transform,"child_world_before":before.m,"child_world_after":s.object_world_matrix(b).unwrap().m}));
}
fn main(){
    let mut input=String::new();std::io::stdin().read_to_string(&mut input).unwrap();
    if std::env::args().any(|a|a=="--apply"){apply_example(&input);return}
    let mut j:Job=serde_json::from_str(&input).unwrap();
    j.active_mesh.recompute_normals();j.other_mesh.recompute_normals();
    let mut s=Scene::new("Join");
    let empty=||Mesh::new("Empty",vec![],vec![]);
    let p=s.add_object("ParentA",empty(),j.parent_a);let q=s.add_object("ParentB",empty(),j.parent_b);
    let a=s.add_object("Active",j.active_mesh,j.active);let b=s.add_object("Other",j.other_mesh,j.other);
    s.set_parent(a,Some(p)).unwrap();s.set_parent(b,Some(q)).unwrap();
    let ids=|m:&Mesh|m.material_slots.iter().map(|n|MaterialId(if n=="Red"{101}else if n=="Blue"{102}else{panic!("Unexpected material")})).collect::<Vec<_>>();
    if j.id_mode{let a_mats=ids(&s.objects[&a].source_mesh);let b_mats=ids(&s.objects[&b].source_mesh);
    s.objects.get_mut(&a).unwrap().materials=a_mats;s.objects.get_mut(&b).unwrap().materials=b_mats;}
    let l=s.duplicate_object(a,"Linked",true).unwrap();
    s.set_parent(l,None).unwrap();s.set_location("Linked",[8.,0.,0.]).unwrap();
    for (name,count) in [("Active",2),("Other",3)]{
        s.add_modifier(name,"Array",ModifierSpec::Array{count,use_relative_offset:true,relative_offset:[1.,0.,0.],use_constant_offset:false,constant_offset:[0.;3],use_merge_vertices:false,merge_threshold:0.01}).unwrap();
    }
    let mut options=JoinOptions::default();
    if j.active_material_index_present{options.material_index_present.insert(a);}
    if j.other_material_index_present{options.material_index_present.insert(b);}
    s.join_source_meshes_with_options("Active",&["Other".to_string()],&options).unwrap();
    let a=&s.objects[&a];
    let linked=&s.objects[&l];
    if j.id_mode{assert_eq!(a.materials,vec![MaterialId(101),MaterialId(102)]);}else{assert!(a.materials.is_empty());}assert_eq!(a.materials,linked.materials);
    assert!(s.objects.get(&b).is_none());
    let mat=s.object_world_matrix(a.id).unwrap();
    let (evaluated,_)=a.evaluate_local_mesh();
    println!("{}",json!({
        "mesh":a.source_mesh,
        "linked_vertices":linked.source_mesh.vertices.len(),
        "linked_same_data":linked.mesh_id==a.mesh_id,
        "active_modifiers":a.modifiers.iter().map(|m|&m.name).collect::<Vec<_>>(),
        "evaluated_vertices":evaluated.vertices.len(),
        "parent":s.objects[&a.parent.unwrap()].name,
        "active_world_matrix":mat.m,
    }));
}
