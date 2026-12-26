use aether_animation::{Action,FCurve,Keyframe};
use aether_animation::codex_w2_nla::*;
fn make()->Action{
    let mut a=Action::new("x");
    a.set_keyframe("location",0,Keyframe::linear(2.,2.));
    a.set_keyframe("location",0,Keyframe::linear(6.,6.));a
}
fn c(a:&Action)->Clip<'_>{
    Clip{action:a,scene_start:0.,scene_end:8.,action_start:2.,action_end:6.,repeat:2.,scale:1.,reverse:false,
    hold:Hold::Forward,blend:Blend::Add,influence:1.,blend_in:0.,blend_out:0.}
}
#[test]
fn exact_mid_key_and_nla_endpoint(){
    let mut f=FCurve::new("x",0);
    for (x,y) in [(0.,1.),(3.,7.),(8.,0.)]{f.insert_keyframe(Keyframe::constant(x,y));}
    assert_eq!(f.evaluate(3.),7.);
    let a=make();let c=c(&a);
    assert_eq!(c.action_time(4.).unwrap(),2.);
    assert_eq!(c.action_time(8.).unwrap(),6.);
}
#[test]
fn missing_components_preserved_and_invalid_tracks_rejected(){
    let a=make();let tr=Track{clips:vec![c(&a)],mute:false};
    assert_eq!(evaluate_channel(&[tr],"location",ChannelKind::Additive,&[1.,2.,3.],8.).unwrap(),vec![7.,2.,3.]);
    let invalid=Track{clips:vec![c(&a),c(&a)],mute:false};
    assert!(evaluate_channel(&[invalid],"location",ChannelKind::Additive,&[0.;3],3.).is_err());
    let mut bad=c(&a);bad.scale=0.;assert!(bad.action_time(2.).is_err());
}
#[test]
fn quaternion_combine_rotates_about_known_axis(){
    let mut a=Action::new("q");let s=std::f64::consts::FRAC_1_SQRT_2;
    for (i,v) in [s,0.,0.,s].into_iter().enumerate(){a.set_keyframe("rotation_quaternion",i,Keyframe::linear(2.,v));}
    let mut c=c(&a);c.influence=0.5;c.blend=Blend::Combine;
    let q=evaluate_channel(&[Track{clips:vec![c],mute:false}],"rotation_quaternion",ChannelKind::Quaternion,&[1.,0.,0.,0.],3.).unwrap();
    assert!((q[3]-std::f64::consts::FRAC_PI_8.sin()).abs()<1e-12);
}
#[test]
fn overlapping_blend_in_takes_precedence_like_blender(){
    let mut a=Action::new("b");
    a.set_keyframe("location",0,Keyframe::linear(2.,10.));
    a.set_keyframe("location",0,Keyframe::linear(6.,10.));
    let clip=Clip{action:&a,scene_start:0.,scene_end:12.,action_start:2.,action_end:6.,repeat:1.,scale:3.,reverse:false,
        hold:Hold::None,blend:Blend::Replace,influence:1.,blend_in:8.,blend_out:8.};
    let v=evaluate_channel(&[Track{clips:vec![clip],mute:false}],"location",ChannelKind::Additive,&[0.;3],8.).unwrap()[0];
    assert!((v-10.).abs()<1e-12);
}
