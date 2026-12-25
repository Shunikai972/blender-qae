#![forbid(unsafe_code)]
use aether_geometry::Mesh;
use aether_io::{fbx_import::models,usda::advanced::*};
use aether_rigging::{Armature,Bone,SkinWeights};
fn fixture()->(Armature,Mesh,SkinWeights,JointTrs){
    let mut arm=Armature::new("Arm");arm.add_bone(Bone::new("Root",None,[0.;3],[0.,1.,0.]));
    (arm,Mesh::new("Point",vec![[2.,0.,0.]],vec![]),SkinWeights{vertex_influences:vec![vec![(0,3.)]]},
    JointTrs{translation:[0.;3],rotation:[1.,0.,0.,0.],scale:[1.;3]})
}
#[test]
fn lbs_normalizes_positive_weights_and_applies_pivot(){
    let(arm,mesh,skin,mut t)=fixture();t.translation=[1.,0.,0.];
    let mut p=t;p.scale=[2.,0.5,-1.];p.translation[2]=0.5;
    let f=RigFrame{frame:3,joints:vec![p],blend_weights:vec![]};
    let (_,v)=evaluate(&mesh,&arm,&skin,&[t],&f).unwrap();
    assert_eq!(v,vec![[3.,0.,0.5]]);
}
#[test]
fn singular_bind_and_unknown_influence_are_errors(){
    let(arm,m,mut weights,t)=fixture();let mut flat=t;flat.scale[1]=0.;
    let f=RigFrame{frame:1,joints:vec![t],blend_weights:vec![]};
    assert!(evaluate(&m,&arm,&weights,&[flat],&f).is_err());
    weights.vertex_influences[0][0].0=2;assert!(evaluate(&m,&arm,&weights,&[t],&f).is_err());
}
#[test]
fn invalid_rotation_and_missing_shape_channels_are_errors(){
    let(arm,m,mut w,t)=fixture();w.vertex_influences[0][0].1=1.;
    let mut r=t;r.rotation=[1.,1.,0.,0.];
    assert!(r.matrix().is_err());let f=RigFrame{frame:1,joints:vec![t],blend_weights:vec![0.4]};
    assert!(export_rig(&m,&arm,&w,&RigSamples{rest:vec![t],frames:vec![f]}).is_err());
}
#[test]
fn source_transforms_do_not_silently_read_other_formats(){assert!(models::read(b"#usda 1.0").is_err());}

#[test]
fn explicit_fbx_interpolation_and_unknown_tangents(){
    use aether_io::fbx_import::clips::Curve;
    let mut c=Curve{target_id:123,target:"Joint".into(),property:"Lcl Rotation".into(),component:"d|Z".into(),key_times:vec![10,30,50],values:vec![2.,8.,1.],flags:vec![4,2,2]};
    assert_eq!(c.sample(0).unwrap(),2.);assert_eq!(c.sample(20).unwrap(),5.);
    assert_eq!(c.sample(31).unwrap(),8.);c.flags[1]=0x102;
    assert_eq!(c.sample(31).unwrap(),1.);assert_eq!(c.sample(30).unwrap(),8.);
    c.flags[0]=8;assert!(c.sample(20).is_err());assert_eq!(c.sample(10).unwrap(),2.);
}
