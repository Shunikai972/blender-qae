use aether_scene::{Scene,frame::{FrameRuntime,FrameDemand,FrameOptions}};
use aether_geometry::{Mesh,Face};
use aether_math::Transform;
use std::time::Instant;
use serde_json::json;
fn main(){
    let mut scene=Scene::new("Demand benchmark");
    let side=32u32;
    let verts:Vec<_>=(0..side*side).map(|i|[(i%side) as f64,(i/side) as f64,(i%7) as f64*0.03]).collect();
    let faces:Vec<_>=(0..side-1).flat_map(|y|(0..side-1).map(move|x|{
        let i=x+y*side;Face{vertices:vec![i,i+1,i+1+side,i+side],material_index:0,smooth:true}
    })).collect();
    let mesh=Mesh::new("grid",verts,faces);
    for i in 0..64{
        scene.add_object(format!("object_{i}"),mesh.clone(),Transform{location:[i as f64*40.,0.,0.],..Default::default()});
    }
    let options=FrameOptions::default();
    let mut trials=Vec::new();
    for _ in 0..3{
        let mut all=FrameRuntime::default();let start=Instant::now();
        let all_done=all.evaluate(&scene,&options,2).unwrap();
        let all_ms=start.elapsed().as_secs_f64()*1000.;
        let mut matrix=FrameRuntime::default();let start=Instant::now();
        let matrix_done=matrix.evaluate_demand(&scene,&options,&FrameDemand::default(),2).unwrap();
        let matrix_ms=start.elapsed().as_secs_f64()*1000.;
        for &id in scene.objects.keys(){assert_eq!(all.matrix(id),matrix.matrix(id));assert!(matrix.world_mesh(id).is_none());}
        trials.push(json!({"all_cold_ms":all_ms,"matrix_only_cold_ms":matrix_ms,"all_evaluations":all_done.len(),"matrix_evaluations":matrix_done.len()}));
    }
    println!("{}",json!({"trials":trials,"objects":scene.objects.len(),"vertices":scene.objects.len()*mesh.vertices.len(),"faces":scene.objects.len()*mesh.faces.len(),"workers":2,"scope":"cold native debug graph; not Blender performance"}));
}
