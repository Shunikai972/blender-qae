use aether_scene::{Scene,ModifierSpec,frame::{FrameRuntime,FrameOptions,FrameDeformOptions,FrameDemand,LatticeBinding,TransformKey,FrameKey},lattice::Lattice};
use aether_geometry::{Mesh,ShapeKey,VertexGroup};
use aether_math::Transform;
use serde::Deserialize;
use serde_json::{json,Map};
use std::io::Read;
use std::sync::Arc;
#[derive(Deserialize)]
struct Case{id:String,mesh:Mesh,target:Transform,parent:Transform,owner:Transform,owner_end:Transform,
    lattice:Lattice,mutated:Lattice,before_array:bool,group:Option<String>,invert:bool,strength:f64}
fn main(){
    let mut input=String::new();std::io::stdin().read_to_string(&mut input).unwrap();
    let cases:Vec<Case>=serde_json::from_str(&input).unwrap();
    let mut out=Map::new();
    for mut c in cases{
        c.mesh.recompute_normals();let mut scene=Scene::new("Cross-lattice");
        let p=scene.add_object("Parent",Mesh::new("Empty",vec![],vec![]),c.parent);
        let owner=scene.add_object("Lattice",Mesh::new("Lattice",vec![],vec![]),c.owner);
        scene.objects.get_mut(&owner).unwrap().object_type="LATTICE".into();
        let target=scene.add_object("Target",c.mesh.clone(),c.target);scene.set_parent(target,Some(p)).unwrap();
        let independent=scene.add_object("SharedOther",c.mesh.clone(),Transform::default());
        let source=scene.objects[&target].mesh_id;scene.objects.get_mut(&independent).unwrap().mesh_id=source;
        scene.add_modifier("Target","Array",ModifierSpec::Array{count:2,use_relative_offset:false,relative_offset:[0.;3],use_constant_offset:true,constant_offset:[1.1,-0.2,0.3],use_merge_vertices:false,merge_threshold:0.01}).unwrap();
        let mut options=FrameOptions::default();
        options.tracks.insert(owner,vec![TransformKey{frame:1.,transform:c.owner},TransformKey{frame:11.,transform:c.owner_end}]);
        let mut deforms=FrameDeformOptions::default();deforms.lattices.insert(owner,c.lattice);
        deforms.bindings.insert(target,vec![LatticeBinding{lattice:owner,insert_before_modifier:if c.before_array{0}else{1},strength:c.strength,vertex_group:c.group.clone(),invert_vertex_group:c.invert}]);
        let demand=FrameDemand::all(&scene);
        let mut rt=FrameRuntime::default();
        let mut control=None;let mut local=None;
        for (i,f) in [1.,6.,6.5,11.,6.,6.].into_iter().enumerate(){
            scene.frame=f;
            if i==5{deforms.lattices.insert(owner,c.mutated.clone());}
            let done=rt.evaluate_with_deformations(&scene,&options,&deforms,&demand,2).unwrap();
            assert!(done.contains(&FrameKey::Local(target)));
            let key=format!("{}.{}",c.id,i);
            out.insert(format!("{key}.local"),json!(rt.local_mesh(target).unwrap().vertices));
            out.insert(format!("{key}.world"),json!(rt.world_mesh(target).unwrap().vertices));
            out.insert(format!("{key}.control"),json!(rt.world_mesh(independent).unwrap().vertices));
            if let Some(old)=control.as_ref(){assert!(Arc::ptr_eq(old,rt.world_mesh(independent).unwrap()));}
            if let Some(old)=local.as_ref(){assert!(!Arc::ptr_eq(old,rt.local_mesh(target).unwrap()));}
            control=rt.world_mesh(independent).cloned();local=rt.local_mesh(target).cloned();
            assert_eq!(rt.source_mesh(source).unwrap().vertices,c.mesh.vertices);
        }
        let last=rt.local_mesh(target).unwrap().clone();
        assert!(rt.evaluate_with_deformations(&scene,&options,&deforms,&demand,2).unwrap().is_empty());
        deforms.bindings.get_mut(&target).unwrap()[0].lattice=p;
        assert!(rt.evaluate_with_deformations(&scene,&options,&deforms,&demand,2).is_err());
        assert!(Arc::ptr_eq(&last,rt.local_mesh(target).unwrap()));
        deforms.bindings.get_mut(&target).unwrap()[0].lattice=owner;
        let last_source=rt.source_mesh(source).unwrap().clone();
        for id in [target,independent]{let mesh=&mut scene.objects.get_mut(&id).unwrap().source_mesh;mesh.shape_keys.push(ShapeKey{name:"ActiveUnsupported".into(),value:0.5,offsets:vec![[0.1,0.,0.];mesh.vertices.len()]});}
        assert!(rt.evaluate_with_deformations(&scene,&options,&deforms,&demand,2).is_err());
        assert!(Arc::ptr_eq(&last,rt.local_mesh(target).unwrap()));assert!(Arc::ptr_eq(&last_source,rt.source_mesh(source).unwrap()));
        for id in [target,independent]{let mesh=&mut scene.objects.get_mut(&id).unwrap().source_mesh;mesh.shape_keys.clear();mesh.vertex_groups.push(VertexGroup{name:"InvalidDuplicate".into(),weights:vec![(0,0.2),(0,0.3)]});}
        deforms.bindings.get_mut(&target).unwrap()[0].insert_before_modifier=0;
        deforms.bindings.get_mut(&target).unwrap()[0].vertex_group=Some("InvalidDuplicate".into());
        assert!(rt.evaluate_with_deformations(&scene,&options,&deforms,&demand,2).is_err());
        assert!(Arc::ptr_eq(&last,rt.local_mesh(target).unwrap()));assert!(Arc::ptr_eq(&last_source,rt.source_mesh(source).unwrap()));
    }
    println!("{}",serde_json::Value::Object(out));
}
