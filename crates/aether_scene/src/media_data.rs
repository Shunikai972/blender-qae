//! BKE metadata for Speaker and MovieClip, independent of playback/decoder backends.
//! No audio generation, filesystem scanning, or decoding is performed by these types.
use aether_core::AetherError;
use serde::{Deserialize,Serialize};
use std::collections::{BTreeMap,BTreeSet};
fn bad(s:&str)->AetherError{AetherError::InvalidInput(s.into())}

#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
pub struct SpeakerData{
    pub sound:Option<u64>,
    pub volume_max:f32,pub volume_min:f32,pub distance_max:f32,pub distance_reference:f32,
    pub attenuation:f32,pub cone_angle_outer:f32,pub cone_angle_inner:f32,pub cone_volume_outer:f32,
    pub volume:f32,pub pitch:f32,pub muted:bool,
}
impl Default for SpeakerData{
    fn default()->Self{Self{sound:None,volume_max:1.,volume_min:0.,distance_max:f32::MAX,distance_reference:1.,
        attenuation:1.,cone_angle_outer:360.,cone_angle_inner:360.,cone_volume_outer:1.,volume:1.,pitch:1.,muted:false}}
}
#[derive(Debug,Clone,Default,Serialize,Deserialize)]
pub struct SpeakerRegistry{
    sounds:BTreeSet<u64>,
    speakers:BTreeMap<u64,SpeakerData>,
}
impl SpeakerRegistry{
    /// Register a sound identity already authorized by the media host. No loading.
    pub fn register_sound(&mut self,id:u64)->Result<(),AetherError>{
        if id==0||!self.sounds.insert(id){return Err(bad("Invalid/duplicate sound identity"))}Ok(())
    }
    pub fn add_speaker(&mut self,id:u64)->Result<(),AetherError>{
        if id==0||self.speakers.contains_key(&id){return Err(bad("Invalid/duplicate speaker identity"))}
        self.speakers.insert(id,SpeakerData::default());Ok(())
    }
    pub fn speaker(&self,id:u64)->Option<&SpeakerData>{self.speakers.get(&id)}
    pub fn link_sound(&mut self,speaker:u64,sound:Option<u64>)->Result<(),AetherError>{
        if sound.is_some_and(|id|!self.sounds.contains(&id)){return Err(bad("Sound not registered"))}
        self.speakers.get_mut(&speaker).ok_or_else(||bad("Speaker not found"))?.sound=sound;
        Ok(())
    }
    pub fn sound_users(&self,id:u64)->usize{self.speakers.values().filter(|s|s.sound==Some(id)).count()}
    pub fn duplicate_speaker(&mut self,source:u64,dest:u64)->Result<(),AetherError>{
        if dest==0||self.speakers.contains_key(&dest){return Err(bad("Invalid duplicate identity"))}
        let data=self.speakers.get(&source).ok_or_else(||bad("Speaker not found"))?.clone();
        self.speakers.insert(dest,data);Ok(())
    }
    pub fn remove_speaker(&mut self,id:u64)->Result<(),AetherError>{
        self.speakers.remove(&id).ok_or_else(||bad("Speaker not found"))?;Ok(())
    }
    pub fn remove_sound(&mut self,id:u64,do_unlink:bool)->Result<(),AetherError>{
        if !self.sounds.contains(&id){return Err(bad("Sound not found"))}
        if self.sound_users(id)>0&&!do_unlink{return Err(bad("Sound has speaker users"))}
        for s in self.speakers.values_mut(){if s.sound==Some(id){s.sound=None;}}
        self.sounds.remove(&id);Ok(())
    }
    /// Explicit RNA-like scalar setter with Blender hard ranges and float32 backing.
    pub fn set_float(&mut self,id:u64,property:&str,value:f64)->Result<f32,AetherError>{
        if !value.is_finite(){return Err(bad("Invalid speaker value"))}
        let sp=self.speakers.get_mut(&id).ok_or_else(||bad("Speaker not found"))?;
        let (slot,lo,hi)=match property{
            "volume_max"=>(&mut sp.volume_max,0.,1.),
            "volume_min"=>(&mut sp.volume_min,0.,1.),
            "distance_max"=>(&mut sp.distance_max,0.,f32::MAX),
            "distance_reference"=>(&mut sp.distance_reference,0.,f32::MAX),
            "attenuation"=>(&mut sp.attenuation,0.,f32::MAX),
            "cone_angle_outer"=>(&mut sp.cone_angle_outer,0.,360.),
            "cone_angle_inner"=>(&mut sp.cone_angle_inner,0.,360.),
            "cone_volume_outer"=>(&mut sp.cone_volume_outer,0.,1.),
            "volume"=>(&mut sp.volume,0.,1.),
            "pitch"=>(&mut sp.pitch,0.1,10.),
            _=>return Err(bad("Unknown speaker scalar property")),
        };
        *slot=value.clamp(lo as f64,hi as f64) as f32;Ok(*slot)
    }
    pub fn set_muted(&mut self,id:u64,muted:bool)->Result<(),AetherError>{
        self.speakers.get_mut(&id).ok_or_else(||bad("Speaker not found"))?.muted=muted;Ok(())
    }
}

/// File naming metadata from an explicitly discovered sequence, not a path glob.
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
pub enum ClipSource{
    Movie{path:String},
    Sequence{prefix:String,suffix:String,digits:u8,first_number:i32},
}
#[derive(Debug,Clone,PartialEq,Serialize,Deserialize)]
pub struct MovieClipData{
    pub source:ClipSource,
    pub start_frame:i32,
    pub frame_offset:i32,
    pub frame_count:u32,
    pub size:[u32;2],
    pub aspect:[f32;2],
}
impl MovieClipData{
    pub fn scene_to_clip_frame(&self,frame:f32)->Result<f32,AetherError>{
        if !frame.is_finite(){return Err(bad("Invalid scene frame"))}
        let out=frame-self.start_frame as f32+1.;
        if !out.is_finite(){return Err(bad("Invalid clip frame"))}Ok(out)
    }
    pub fn clip_to_scene_frame(&self,frame:f32)->Result<f32,AetherError>{
        if !frame.is_finite(){return Err(bad("Invalid clip frame"))}
        let out=frame+self.start_frame as f32-1.;
        if !out.is_finite(){return Err(bad("Invalid scene frame"))}Ok(out)
    }
    /// Zero-based sample index; frame_offset moves samples, not tracking marker time.
    pub fn source_index(&self,scene_frame:i32)->Result<i64,AetherError>{
        Ok(i64::from(scene_frame)-i64::from(self.start_frame)+i64::from(self.frame_offset))
    }
    /// Resolve file name only, without reading files. Bounds are exposed separately
    /// because BKE names can be resolved beyond the clip length.
    pub fn source_path(&self,scene_frame:i32)->Result<String,AetherError>{
        let index=self.source_index(scene_frame)?;
        match &self.source{
            ClipSource::Movie{path}=>Ok(path.clone()),
            ClipSource::Sequence{prefix,suffix,digits,first_number}=>{
                if *digits>12||prefix.contains('\0')||suffix.contains('\0'){return Err(bad("Invalid sequence format"))}
                if *digits==0{return Ok(format!("{prefix}{suffix}"))}
                let number=i64::from(*first_number)+index;
                Ok(format!("{prefix}{number:0width$}{suffix}",width=*digits as usize))
            }
        }
    }
    pub fn in_source_bounds(&self,scene_frame:i32)->bool{
        self.source_index(scene_frame).is_ok_and(|i|i>=0 && i<i64::from(self.frame_count))
    }
}
