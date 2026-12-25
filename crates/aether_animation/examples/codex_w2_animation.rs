use aether_animation::{Action,FCurve,Keyframe,Interpolation,Extrapolation};
use aether_animation::codex_w2_nla::*;
fn make(path:&str,values:&[(usize,[f64;2])])->Action{
    let mut a=Action::new(path);
    for &(i,[v,w]) in values{a.set_keyframe(path,i,Keyframe::linear(2.,v));a.set_keyframe(path,i,Keyframe::linear(6.,w));}
    a
}
fn clip(a:&Action,mode:Blend)->Clip<'_>{
    Clip{action:a,scene_start:0.,scene_end:12.,action_start:2.,action_end:6.,scale:1.5,repeat:2.,
        reverse:false,hold:Hold::Forward,blend:mode,influence:1.,blend_in:0.,blend_out:0.}
}
fn main(){
    let mut c=FCurve::new("location",0);
    for (f,v) in [(1.,2.),(4.,8.),(9.,-3.)]{c.insert_keyframe(Keyframe::constant(f,v));}
    let cv=[1.,2.,3.999,4.,4.001,9.,12.].map(|f|c.evaluate(f));
    let mut b=FCurve::new("location",0);
    b.insert_keyframe(Keyframe{frame:1.,value:2.,interpolation:Interpolation::Bezier,handle_left:[-1.,-3.],handle_right:[18.,13.]});
    b.insert_keyframe(Keyframe{frame:9.,value:6.,interpolation:Interpolation::Bezier,handle_left:[-8.,-13.],handle_right:[12.,4.]});
    let bv=[-3.,0.,1.,2.,3.25,5.,7.75,9.,10.,15.].map(|f|b.evaluate_with_extrapolation(f,Extrapolation::Linear));
    let a=make("location",&[(0,[1.,5.])]);
    let times=[-1.,0.,1.25,4.,6.,7.25,12.,13.];
    let forward=times.map(|t|evaluate_channel(&[Track{clips:vec![clip(&a,Blend::Replace)],mute:false}],"location",ChannelKind::Additive,&[0.;3],t).unwrap()[0]);
    let reverse=times.map(|t|evaluate_channel(&[Track{clips:vec![Clip{reverse:true,..clip(&a,Blend::Replace)}],mute:false}],"location",ChannelKind::Additive,&[0.;3],t).unwrap()[0]);
    let upper=make("location",&[(0,[-0.2,0.8]),(1,[2.,-3.])]);
    let modes=[Blend::Replace,Blend::Add,Blend::Subtract,Blend::Multiply,Blend::Combine];
    let out=modes.map(|mode|[1.25,4.,6.,7.25,12.].map(|t|{
        let mut c=clip(&upper,mode);c.influence=0.37;
        evaluate_channel(&[Track{clips:vec![clip(&a,Blend::Replace)],mute:false},Track{clips:vec![c],mute:false}],"location",ChannelKind::Additive,&[0.;3],t).unwrap()
    }));
    let lower=make("scale",&[(0,[1.5,2.]),(1,[0.5,1.]),(2,[1.,3.])]);
    let upper=make("scale",&[(0,[2.,4.]),(2,[0.25,0.5])]);
    let scale=[1.25,4.,6.,7.25,12.].map(|t|{
        let mut c=clip(&upper,Blend::Combine);c.influence=0.37;evaluate_channel(
            &[Track{clips:vec![clip(&lower,Blend::Replace)],mute:false},Track{clips:vec![c],mute:false}],"scale",ChannelKind::Multiplicative,&[1.;3],t).unwrap()});
    let h=std::f64::consts::FRAC_1_SQRT_2;
    let qlower=make("rotation_quaternion",&[(0,[h,h]),(1,[h,h]),(2,[0.;2]),(3,[0.;2])]);
    let quaternion=[1.,-1.].map(|sign|{
        let qupper=make("rotation_quaternion",&[(0,[sign*h;2]),(1,[0.;2]),(2,[0.;2]),(3,[sign*h;2])]);
        [1.25,4.,6.,7.25,12.].map(|t|{
            let mut u=clip(&qupper,Blend::Combine);u.influence=0.37;
            evaluate_channel(&[Track{clips:vec![clip(&qlower,Blend::Replace)],mute:false},Track{clips:vec![u],mute:false}],
                "rotation_quaternion",ChannelKind::Quaternion,&[1.,0.,0.,0.],t).unwrap()
        })
    });
    println!("{{\"constant\":{:?},\"bezier\":{:?},\"forward\":{:?},\"reverse\":{:?},\"blend\":{:?},\"scale\":{:?},\"quaternion\":{:?}}}",cv,bv,forward,reverse,out,scale,quaternion);
}
