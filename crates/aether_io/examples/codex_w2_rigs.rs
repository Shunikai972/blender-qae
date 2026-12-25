#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face,ShapeKey};
use aether_io::{fbx_binary::export_fbx_oriented_rig_motion,fbx_import::{models,clips,skin},usda::advanced::*};
use aether_rigging::{Armature,Bone,SkinWeights};
use serde_json::{json,Value};
use std::path::Path;
fn point(m:Matrix,v:[f64;3])->[f64;3]{std::array::from_fn(|i|m[i][3]+(0..3).map(|k|m[i][k]*v[k]).sum::<f64>())}
fn rot(i:usize,k:f64)->[f64;4]{
    let axes=[[0.2,0.6,0.9],[0.65,-0.72,0.4],[0.4,0.92,-0.3]];
    let a=axes[i%3];
    let l=a.iter().map(|x|x*x).sum::<f64>().sqrt();
    let (s,c)=((19.+11.*i as f64+k*(2.+i as f64))*0.5_f64.to_radians()).sin_cos();
    [c,s*a[0]/l,s*a[1]/l,s*a[2]/l]
}
fn fixtures()->(Mesh,Armature,SkinWeights,RigSamples){
    let mut arm=Armature::new("W2");
    let mut r=vec![];
    for (i,p) in [None,Some(0),Some(1),Some(0),Some(3)].into_iter().enumerate(){
        let t=if i==0{[0.2,-0.15,0.3]}else{[0.15*(i as f64-2.),0.8,0.11]};
        let name=format!("B{i}");
        arm.add_bone(Bone::new(&name,p.map(|j|format!("B{j}")),[0.,i as f64,0.],[0.,i as f64+0.8,0.]));
        r.push(JointTrs{translation:t,rotation:rot(i,0.),scale:[1.;3]});
    }
    let mut m=Mesh::new("W2Body",vec![[0.1,0.2,0.4],[0.85,0.3,0.2],[-0.3,1.,0.6],[0.2,1.15,0.85]],vec![
        Face{vertices:vec![0,1,2],smooth:false,material_index:0},Face{vertices:vec![0,2,3],smooth:false,material_index:0}]);
    m.shape_keys.push(ShapeKey{name:"Morph".into(),value:0.0,offsets:vec![[0.02,0.01,-0.05];4]});
    let weights=SkinWeights{vertex_influences:(0..4).map(|i|(0..5).filter(|&j|j!=i).zip([0.125,0.1875,0.3125,0.375]).collect()).collect()};
    let frames=[1,4,9].into_iter().map(|f|{let k=f64::from(f-1);RigFrame{frame:f,joints:r.iter().enumerate().map(|(i,j)|
        JointTrs{translation:std::array::from_fn(|a|j.translation[a]+0.013*(a+1) as f64*k),rotation:rot(i,k),
            scale:if i==0{[1.+k*0.012,1.-k*0.004,1.+k*0.006]}else{[1.;3]}}).collect(),blend_weights:vec![k as f32/16.]}}).collect();
    (m,arm,weights,RigSamples{rest:r,frames})
}
fn foreign(bytes:&[u8])->Value{
    let model=models::read(bytes).unwrap();let mesh=skin::read(bytes).unwrap();let cs=clips::read(bytes).unwrap();
    assert_eq!(mesh.len(),1);assert_eq!(cs.len(),1);let m=&mesh[0];let clip=&cs.values().next().unwrap();let layer=clip.layers.values().next().unwrap();
    let ticks=[1,2,4,6,9].map(|f|((f as f64/24.)*clips::TICKS_PER_SECOND as f64).round() as i64);
    let verts=ticks.map(|t|m.evaluate(&model,layer,t).unwrap().into_iter().map(|v|point(model.source_to_blender,v)).collect::<Vec<_>>());
    let mut weights=std::collections::BTreeMap::new();for c in &m.clusters{let mut w=vec![0.;m.positions.len()];for (&i,&a) in c.indexes.iter().zip(&c.weights){w[i]=a;}weights.insert(model.nodes[&c.bone_id].name.clone(),w);}
    let mut rest=std::collections::BTreeMap::new();for c in &m.clusters{let x=mul(c.bind_world,c.mesh_to_bone);rest.insert(model.nodes[&c.bone_id].name.clone(),mul(model.source_to_blender,x));}
    json!({"verts":verts,"weights":weights,"bind_mesh_world":rest})
}
fn main(){
    let args:Vec<_>=std::env::args().skip(1).collect();let p=Path::new(&args[1]);
    if args[0]=="foreign"{
        println!("{}",foreign(&std::fs::read(p).unwrap()));return;
    }
    let(m,arm,weights,samples)=fixtures();let bytes=export_fbx_oriented_rig_motion("W2Body",&m,&arm,&weights,&samples).unwrap();
    std::fs::write(p,&bytes).unwrap();
    let model=models::read(&bytes).unwrap();let meshes=skin::read(&bytes).unwrap();let cs=clips::read(&bytes).unwrap();let layer=cs.values().next().unwrap().layers.values().next().unwrap();
    let world=world_matrices(&arm,&samples.rest.iter().map(|r|r.matrix().unwrap()).collect::<Vec<_>>()).unwrap();
    let mut verts=vec![];let mut evaluated=vec![];let mut raw_world=vec![];let mut decoded_world=vec![];
    for f in &samples.frames{let ticks=((f64::from(f.frame-1)/24.)*clips::TICKS_PER_SECOND as f64).round() as i64;
        let (w,v)=evaluate(&m,&arm,&weights,&samples.rest,f).unwrap();
        verts.push(v);raw_world.push(w);
        evaluated.push(meshes[0].evaluate(&model,layer,ticks).unwrap());
        decoded_world.push(arm.bones.iter().map(|b|{let id=model.nodes.iter().find(|(_,m)|m.name==b.name).unwrap().0;
            model.world_at(*id,false,layer,ticks).unwrap()}).collect::<Vec<_>>());}
    let mut binds=vec![];
    for b in &arm.bones{
        let id=model.nodes.iter().find(|(_,m)|m.name==b.name).unwrap().0;
        binds.push(meshes[0].clusters.iter().find(|c|c.bone_id==*id).unwrap().bind_world);}
    println!("{}",json!({"verts":verts,"import_verts":evaluated,"world":raw_world,"import_world":decoded_world,"bind":world,"import_bind":binds}));
}
