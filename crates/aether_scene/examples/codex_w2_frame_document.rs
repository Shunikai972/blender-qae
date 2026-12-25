use aether_scene::{Scene,frame_document::FrameDocument,frame::{FrameRuntime,FrameDemand}};
use aether_math::{Transform,Mat4};
use aether_geometry::Mesh;
use serde::Deserialize;
use serde_json::json;
use std::io::Read;
#[derive(Deserialize)]
struct Case{id:String,mode:String,parent:Transform,new_parent:Transform,child:Transform,parent_inverse:Mat4}
fn main(){
    let mut input=String::new();std::io::stdin().read_to_string(&mut input).unwrap();
    let cases:Vec<Case>=serde_json::from_str(&input).unwrap();
    let results:Vec<_>=cases.into_iter().enumerate().map(|(case_index,case)|{
        let mut scene=Scene::new("Document");
        let p=scene.add_object("Parent",Mesh::create_box("Parent",[2.;3]),case.parent);
        let q=scene.add_object("NewParent",Mesh::new("Empty",vec![],vec![]),case.new_parent);
        let c=scene.add_object("Child",Mesh::create_box("Child",[1.;3]),case.child);
        scene.set_parent(c,Some(p)).unwrap();
        let mut doc=FrameDocument::new(scene);doc.options.parent_inverse.insert(c,case.parent_inverse);
        let mut r=FrameRuntime::default();
        r.evaluate_demand(&doc.scene,&doc.options,&FrameDemand::default(),1).unwrap();
        let before=r.matrix(c).unwrap();
        match case.mode.as_str(){
            "REPARENT"=>doc.reparent_keep_world(c,Some(q)).unwrap(),
            "APPLY"=>doc.apply_transform_keep_children(p).unwrap(),
            _=>panic!("Unexpected fixture mode"),
        }
        r.evaluate_demand(&doc.scene,&doc.options,&FrameDemand::default(),1).unwrap();
        let after=r.matrix(c).unwrap();
        assert!(before.m.iter().flatten().zip(after.m.iter().flatten()).all(|(a,b)|(a-b).abs()<1e-8));
        let path=std::env::current_dir().unwrap().join(format!("target/codex_w2_core/frame_document_{}_{}.json",std::process::id(),case_index));
        doc.save_json_atomic(&path).unwrap();let restored=FrameDocument::load_json_checked(&path,10_000_000).unwrap();std::fs::remove_file(path).unwrap();
        let mut reload=FrameRuntime::default();reload.evaluate_demand(&restored.scene,&restored.options,&FrameDemand::default(),1).unwrap();
        assert_eq!(reload.matrix(c).unwrap(),after);
        json!({"id":case.id,"before":before.m,"after":after.m,"restored":reload.matrix(c).unwrap().m,
             "parent":restored.scene.objects[&c].parent.unwrap().0,"inverse":restored.options.parent_inverse[&c].m})
    }).collect();
    println!("{}",serde_json::to_string(&results).unwrap());
}
