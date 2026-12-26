//! Math for Blender's Track Position node. The caller resolves the clip, track
//! and evaluated size; this module neither decodes movies nor tracks pixels.

#[derive(Debug,Clone,Copy)]
pub struct Marker { pub frame:i32, pub pos:[f32;2], pub disabled:bool }
#[derive(Debug,Clone,Copy)]
pub enum Mode { Absolute, RelativeStart, RelativeFrame(i32), AbsoluteFrame(i32) }
#[derive(Debug,Clone,Copy,PartialEq,Default)]
pub struct TrackPosition { pub x:f32, pub y:f32, pub speed:[f32;4] }

/// Return pixel position and two signed nearest-frame velocities. Ordered
/// markers are clip-local frame numbers, while the mode's frame is scene time.
pub fn evaluate(markers:&[Marker], size:[u32;2], clip_start:i32, frame:i32, mode:Mode)
 -> Result<TrackPosition,String> {
    if markers.is_empty(){return Ok(TrackPosition::default());}
    if size.contains(&0) || markers.windows(2).any(|p|p[0].frame>=p[1].frame)
        || markers.iter().any(|m|!m.pos.iter().all(|v|v.is_finite())) { return Err("Invalid track or clip dimensions".into()); }
    let local=|scene:i32| i64::from(scene)-i64::from(clip_start)+1;
    let lookup=|f:i64|{
        // Exact Blender v5.2.2 BKE_tracking_marker_get interval and final clamp.
        // On a gap this is not always a simple predecessor lookup.
        let (mut lo,mut hi)=(0isize,markers.len() as isize);
        while lo<hi {
            let mid=(lo+hi)/2;
            let m=markers[mid as usize];
            match i64::from(m.frame).cmp(&f){
                std::cmp::Ordering::Equal=>return m.pos,
                std::cmp::Ordering::Less=>lo=mid+1,
                std::cmp::Ordering::Greater=>hi=mid-1,
            }
        }
        markers[hi.clamp(0,markers.len() as isize-1) as usize].pos
    };
    let now=local(match mode {Mode::AbsoluteFrame(f)=>f,_=>frame});
    let cur=lookup(now);
    let pivot=match mode{
        Mode::RelativeStart=>markers.iter().find(|m|!m.disabled).map_or([0.;2],|m|m.pos),
        // The v5.2.2 compositor implementation uses the Frame socket directly,
        // not an offset from the current frame as the UI description implies.
        Mode::RelativeFrame(f)=>lookup(local(f)),
        _=>[0.;2],
    };
    let adjacent=|f:i64| markers.binary_search_by_key(&f,|m|i64::from(m.frame)).ok()
        .filter(|&i|!markers[i].disabled).map_or(cur,|i|markers[i].pos);
    let prev=adjacent(now-1);let next=adjacent(now+1);
    let [w,h]=size.map(|v|v as f32);
    let out=TrackPosition{x:(cur[0]-pivot[0])*w,y:(cur[1]-pivot[1])*h,
        speed:[(prev[0]-cur[0])*w,(prev[1]-cur[1])*h,(cur[0]-next[0])*w,(cur[1]-next[1])*h]};
    if !out.x.is_finite() || !out.y.is_finite() || !out.speed.iter().all(|v|v.is_finite()){return Err("Non-finite track evaluation".into());}
    Ok(out)
}

#[cfg(test)] mod tests{
    use super::*;
    #[test] fn missing_track_and_invalid_input(){
        assert_eq!(evaluate(&[],[0,0],1,1,Mode::Absolute).unwrap(),TrackPosition::default());
        let m=Marker{frame:2,pos:[0.5,0.2],disabled:false};
        assert!(evaluate(&[m,m],[4,2],1,2,Mode::Absolute).is_err());
    }
}