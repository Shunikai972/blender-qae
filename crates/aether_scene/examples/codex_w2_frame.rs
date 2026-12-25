use aether_scene::{Scene,ModifierSpec,frame::*};
use aether_geometry::{Mesh,Face};
use aether_math::{Transform,Mat4,Vec3};
use serde_json::{json,Map,Value};
use std::sync::Arc;
fn t(l:[f64;3],r:[f64;3],s:[f64;3])->Transform {Transform{location:l,rotation_euler:r,scale:s}}
fn empty()->Mesh {Mesh::new("Empty",vec![],vec![])}
fn main(){
    let mut scene=Scene::new("W2");
    let pt=t([2.,-1.,3.],[0.2,0.3,-0.4],[2.,1.5,0.75]);
    let p=scene.add_object("Parent",empty(),pt);
    let mesh=Mesh::new("Triangle",vec![[0.,0.,0.],[1.,0.25,0.],[0.,1.,0.5]],vec![Face{vertices:vec![0,1,2],material_index:0,smooth:false}]);
    let c=scene.add_object("Child",mesh.clone(),t([0.3,1.,2.],[-0.2,0.1,0.3],[1.,0.7,1.4]));
    let g=scene.add_object("Grandchild",mesh.clone(),t([-1.,0.5,0.1],[0.1,0.4,0.],[0.8,1.,1.]));
    let shared=scene.add_object("Shared",mesh.clone(),t([8.,0.,0.],[0.;3],[1.;3]));
    let source=scene.objects[&c].mesh_id;
    scene.objects.get_mut(&g).unwrap().mesh_id=source;
    scene.objects.get_mut(&shared).unwrap().mesh_id=source;
    scene.objects.get_mut(&c).unwrap().parent=Some(p);
    scene.objects.get_mut(&g).unwrap().parent=Some(c);
    scene.add_modifier("Child","Array",ModifierSpec::Array{count:3,use_relative_offset:false,relative_offset:[0.;3],use_constant_offset:true,constant_offset:[1.2,-0.3,0.1],use_merge_vertices:false,merge_threshold:0.001}).unwrap();
    let target=scene.add_object("Target",empty(),t([5.,-2.,4.],[0.;3],[1.;3]));
    let leaf=scene.add_object("Part",mesh.clone(),t([0.5,0.25,1.],[0.1,-0.2,0.3],[1.;3]));
    let nested=scene.add_object("Nested",empty(),t([1.,0.,2.],[0.,0.,0.6],[1.2,1.1,1.]));
    let root=scene.add_object("Instancer",empty(),t([7.,3.,1.],[0.1,0.5,-0.2],[1.1,1.3,1.]));
    let mut options=FrameOptions::default();
    options.parent_inverse.insert(c,Mat4::from_translation(Vec3::new(-0.2,0.4,-0.1)));
    let mut pt2=pt;pt2.location=[6.,1.,-2.];
    options.tracks.insert(p,vec![TransformKey{frame:1.,transform:pt},TransformKey{frame:11.,transform:pt2}]);
    options.copy_location.insert(g,vec![CopyLocation{target,axes:[true,false,true],invert:[true,false,false],use_offset:true,influence:0.4}]);
    options.collections.insert(nested,CollectionInstance{members:vec![leaf],offset:[0.2,0.3,-0.4]});
    options.collections.insert(root,CollectionInstance{members:vec![nested],offset:[1.,-0.1,0.2]});
    options.root_instancers.push(root);
    let mut rt=FrameRuntime::default();
    let mut output=Map::new();
    let mut prev_shared=None;
    let mut prev_local=None;
    for (i,frame) in [1.,7.,4.5,11.,1.,1.].into_iter().enumerate(){
        scene.frame=frame;
        let done=rt.evaluate(&scene,&options,2).unwrap();
        let k=format!("frame.{i}");
        for (name,id) in [("Parent",p),("Child",c),("Grandchild",g),("Shared",shared)]{
            output.insert(format!("{k}.{name}.matrix"),json!(rt.matrix(id).unwrap().m));
            if id!=p {output.insert(format!("{k}.{name}.vertices"),json!(rt.world_mesh(id).unwrap().vertices));}
        }
        let instance=rt.instances().iter().find(|f|f.object==leaf).unwrap();
        output.insert(format!("{k}.instance"),json!(instance.matrix.m));
        assert!(Arc::ptr_eq(rt.local_mesh(g).unwrap(),rt.local_mesh(shared).unwrap()));
        assert!(Arc::ptr_eq(rt.local_mesh(g).unwrap(),rt.source_mesh(source).unwrap()));
        if let Some(old)=prev_shared.as_ref(){assert!(Arc::ptr_eq(old,rt.world_mesh(shared).unwrap()));}
        if let Some(old)=prev_local.as_ref(){assert!(Arc::ptr_eq(old,rt.local_mesh(c).unwrap()));}
        prev_shared=rt.world_mesh(shared).cloned();prev_local=rt.local_mesh(c).cloned();
        if i==5 {assert!(done.is_empty())}
    }
    let old=rt.source_mesh(source).unwrap().clone();
    let old_world=rt.world_mesh(c).unwrap().clone();
    for id in [c,g,shared] {
        scene.objects.get_mut(&id).unwrap().source_mesh.vertices[0][2]=0.7;
    }
    rt.evaluate(&scene,&options,2).unwrap();
    assert_eq!(old.vertices[0][2],0.);
    assert_eq!(rt.source_mesh(source).unwrap().vertices[0][2],0.7);
    assert!(!Arc::ptr_eq(&old_world,rt.world_mesh(c).unwrap()));
    for (name,id) in [("Child",c),("Grandchild",g),("Shared",shared)]{
        output.insert(format!("mutation.{name}.vertices"),json!(rt.world_mesh(id).unwrap().vertices));
    }
    let last=rt.world_mesh(g).unwrap().clone();
    scene.objects.get_mut(&p).unwrap().parent=Some(g);
    scene.frame=25.;
    assert!(rt.evaluate(&scene,&options,2).is_err());
    assert_eq!(rt.frame(),Some(1.));
    assert!(Arc::ptr_eq(&last,rt.world_mesh(g).unwrap()));
    scene.objects.get_mut(&p).unwrap().parent=None;
    options.collections.get_mut(&nested).unwrap().members.push(root);
    assert!(rt.evaluate(&scene,&options,2).is_err());
    assert!(Arc::ptr_eq(&last,rt.world_mesh(g).unwrap()));
    options.collections.get_mut(&nested).unwrap().members.pop();
    scene.objects.remove(&g);
    options.copy_location.remove(&g);
    rt.evaluate(&scene,&options,2).unwrap();
    assert!(rt.world_mesh(g).is_none());
    assert!(!last.vertices.is_empty());
    output.insert("invariants".into(),json!({"cow":true,"failed_frames_atomic":true,"orphan_snapshot":true,"clean_frame_no_work":true}));
    println!("{}",Value::Object(output));
}
