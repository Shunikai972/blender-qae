use aether_scene::media_data::{SpeakerRegistry,ClipSource,MovieClipData};
use serde_json::json;
fn main(){
    let mut r=SpeakerRegistry::default();
    r.add_speaker(1).unwrap();
    let default=r.speaker(1).unwrap().clone();
    r.set_float(1,"volume",-2.).unwrap();
    r.set_float(1,"pitch",0.01).unwrap();
    r.set_float(1,"volume_min",3.).unwrap();
    r.set_float(1,"distance_reference",-4.).unwrap();
    r.set_float(1,"cone_angle_inner",400.).unwrap();
    r.set_float(1,"attenuation",0.25).unwrap();
    r.set_muted(1,true).unwrap();
    let mutated=r.speaker(1).unwrap().clone();
    r.register_sound(24).unwrap();r.link_sound(1,Some(24)).unwrap();r.duplicate_speaker(1,2).unwrap();
    assert_eq!(r.sound_users(24),2);
    assert!(r.remove_sound(24,false).is_err());
    r.remove_speaker(1).unwrap();assert_eq!(r.sound_users(24),1);
    r.remove_sound(24,true).unwrap();assert_eq!(r.speaker(2).unwrap().sound,None);
    let clip=MovieClipData{source:ClipSource::Sequence{prefix:"shot_".into(),suffix:".png".into(),digits:4,first_number:17},
        start_frame:5,frame_offset:2,frame_count:20,size:[16,16],aspect:[1.,1.]};
    assert_eq!(clip.scene_to_clip_frame(5.5).unwrap(),1.5);
    assert_eq!(clip.clip_to_scene_frame(2.5).unwrap(),6.5);
    assert_eq!(clip.source_path(5).unwrap(),"shot_0019.png");
    assert!(!clip.in_source_bounds(24));
    assert_eq!(clip.source_index(5).unwrap(),2);
    println!("{}",json!({"defaults":default,"mutation":mutated,"native_invariants":true}));
}
