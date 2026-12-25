#![forbid(unsafe_code)]
use aether_geometry::{Mesh,Face};
use aether_io::{fbx_binary::export_fbx_oriented_rig_motion,fbx_import::{models,skin},usda::advanced::*};
use aether_rigging::{Armature,Bone,SkinWeights};
fn fixture()->(Armature,Mesh,SkinWeights,RigSamples){
    let mut arm=Armature::new("One");
    arm.add_bone(Bone::new("Bone",None,[0.;3],[0.,1.,0.]));
    let m=Mesh::new("Triangle",vec![[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]],vec![Face{vertices:vec![0,1,2],smooth:false,material_index:0}]);
    let skin=SkinWeights{vertex_influences:vec![vec![(0,1.)];3]};
    let a=std::f64::consts::FRAC_1_SQRT_2;
    let rest=JointTrs{translation:[0.3,-0.6,0.2],rotation:[a,0.,a,0.],scale:[1.;3]};
    let samples=RigSamples{rest:vec![rest],frames:vec![RigFrame{frame:1,joints:vec![rest],blend_weights:vec![]}]};
    (arm,m,skin,samples)
}
#[test]
fn aligned_gimbal_case_has_correct_rest_model_and_bind(){
    let (a,m,w,s)=fixture();
    let data=export_fbx_oriented_rig_motion("Body",&m,&a,&w,&s).unwrap();
    let actual=skin::read(&data).unwrap();let nodes=models::read(&data).unwrap();let c=&actual[0].clusters[0];
    let expected=s.rest[0].matrix().unwrap();
    for i in 0..4{for j in 0..4{assert_eq!(nodes.source_to_blender[i][j],if i==j{1.}else{0.});}}
    for x in [c.bind_world,nodes.world(c.bone_id,false).unwrap()] {
        for i in 0..4{for j in 0..4{assert!((x[i][j]-expected[i][j]).abs()<1e-7);}}
    }
    let inverse=mul(c.bind_world,c.mesh_to_bone);for i in 0..4{for j in 0..4{assert!((inverse[i][j]-if i==j{1.}else{0.}).abs()<1e-7);}}
}
#[test]
fn reject_nonrigid_bind_and_wrong_joint_count(){
    let (a,m,w,mut s)=fixture();s.rest[0].scale[1]=0.5;
    assert!(export_fbx_oriented_rig_motion("Body",&m,&a,&w,&s).is_err());
    s.rest[0].scale=[1.;3];s.frames[0].joints.clear();
    assert!(export_fbx_oriented_rig_motion("Body",&m,&a,&w,&s).is_err());
}
