#![forbid(unsafe_code)]
use aether_compositor::codex_track_position::{evaluate, Marker, Mode};
fn main()->Result<(),String>{
 let markers=[
  Marker{frame:1,pos:[0.125,0.25],disabled:true},
  Marker{frame:2,pos:[0.25,0.5],disabled:false},
  Marker{frame:3,pos:[0.75,0.625],disabled:false},
  Marker{frame:5,pos:[0.375,0.875],disabled:false},
  Marker{frame:6,pos:[0.875,0.125],disabled:true}];
 for frame in [9,10,11,12,13,14,15,17]{for (i,mode) in [Mode::Absolute,Mode::RelativeStart,Mode::RelativeFrame(11),Mode::AbsoluteFrame(12)].into_iter().enumerate(){
    let r=evaluate(&markers,[32,16],10,frame,mode)?;
    println!("{frame}_{i} {} {} {} {} {} {}",r.x,r.y,r.speed[0],r.speed[1],r.speed[2],r.speed[3]);
 }} Ok(())
}