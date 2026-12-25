//! Atomic explicit duplicate + slide of simple strips, no UI-dependent collision shuffling.
use crate::{SequenceTimeline, Strip, StripKind};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone)]
pub struct DuplicatePreview {
    pub timeline: SequenceTimeline,
    pub copies: BTreeMap<String, String>,
}

fn choose_name(original: &str, used: &BTreeSet<String>) -> Result<String, String> {
    let base = original.rsplit_once('.').filter(|(_, suffix)| suffix.len() >= 3 && suffix.chars().all(|c| c.is_ascii_digit()))
        .map_or(original, |(base, _)| base);
    for i in 1..=99999 {
        let n = format!("{base}.{i:03}");
        if n.len() > 63 { return Err("Duplicate name exceeds portable strip name length".into()); }
        if !used.contains(&n) { return Ok(n); }
    }
    Err("Strip name space exhausted".into())
}
fn bounds(s: &Strip) -> Result<(i32, i32), String> {
    if s.frame_duration <= 0 || !(1..=128).contains(&s.channel) { return Err("Invalid strip duration/channel".into()); }
    let end = s.frame_start.checked_add(s.frame_duration).ok_or("Strip frame range overflow")?;
    Ok((s.frame_start, end))
}
fn overlaps(a: &Strip, b: &Strip) -> bool {
    if a.channel != b.channel { return false; }
    // Both ranges validated before call.
    a.frame_start < b.frame_start + b.frame_duration && b.frame_start < a.frame_start + a.frame_duration
}
pub fn duplicate_move(
    tl: &SequenceTimeline, selected: &BTreeSet<String>, frame_delta: i32, channel_delta: i32,
) -> Result<DuplicatePreview, String> {
    if selected.is_empty() { return Err("No selected strips".into()); }
    if tl.strips.len()>100_000 || selected.len()>10_000{return Err("Explicit VSE duplicate budget exceeded".into())}
    if !tl.fps.is_finite() || tl.fps <= 0.0 { return Err("Invalid timeline frame rate".into()); }
    let mut names = BTreeSet::new();
    for s in &tl.strips {
        bounds(s)?;
        if s.name.is_empty() || !names.insert(s.name.clone()) { return Err("Invalid/duplicate strip name".into()); }
        if !s.opacity.is_finite() { return Err("Non-finite strip opacity".into()); }
    }
    if !selected.is_subset(&names) { return Err("Stale selected strip name".into()); }
    let mut timeline = tl.clone();
    let mut copies = BTreeMap::new();
    for source in tl.strips.iter().filter(|s| selected.contains(&s.name)) {
        if source.locked { return Err(format!("Selected strip {} is locked", source.name)); }
        // Color strips own their literal source state. Other media/scene/effect
        // strips need data ownership/link semantics not represented by this IR.
        if source.kind != StripKind::Color {
            return Err(format!("Strip {} requires media/effect data ownership context", source.name));
        }
        let mut copy = source.clone();
        copy.name = choose_name(&source.name, &names)?;
        copy.frame_start = copy.frame_start.checked_add(frame_delta).ok_or("Frame delta overflow")?;
        let ch = i32::try_from(copy.channel).map_err(|_|"Invalid channel")?
            .checked_add(channel_delta).ok_or("Channel delta overflow")?;
        copy.channel = u32::try_from(ch).map_err(|_|"Invalid destination channel")?;
        bounds(&copy)?;
        if timeline.strips.iter().any(|s| overlaps(s, &copy)) {
            return Err(format!("Collision at destination for {}: overlap-shuffle context is unimplemented", source.name));
        }
        names.insert(copy.name.clone());
        copies.insert(source.name.clone(), copy.name.clone());
        timeline.strips.push(copy);
    }
    Ok(DuplicatePreview { timeline, copies })
}


#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct HandleSelection {
    pub strips: BTreeSet<String>,
    pub left: BTreeSet<String>,
    pub right: BTreeSet<String>,
}

pub fn select_handles(tl:&SequenceTimeline, selection:&HandleSelection,side:&str)->Result<HandleSelection,String>{
    if !matches!(side,"LEFT"|"RIGHT"|"BOTH"|"LEFT_NEIGHBOR"|"RIGHT_NEIGHBOR"|"BOTH_NEIGHBORS"){
        return Err("Invalid sequencer handle side".into())
    }
    if tl.strips.len()>100_000{return Err("Explicit VSE selection budget exceeded".into())}
    let mut names=BTreeSet::new();
    for s in &tl.strips {
        bounds(s)?;
        if s.name.is_empty() || !names.insert(s.name.clone()) {return Err("Invalid/duplicate strip name".into())}
    }
    if !selection.strips.is_subset(&names)||!selection.left.is_subset(&selection.strips)||!selection.right.is_subset(&selection.strips){
        return Err("Stale/inconsistent handle selection".into())
    }
    let mut out=selection.clone();
    for s in tl.strips.iter().filter(|s|selection.strips.contains(&s.name)){
        if matches!(side,"LEFT"|"RIGHT"|"BOTH") {
            if side=="LEFT"{out.right.remove(&s.name);}
            if side=="RIGHT"{out.left.remove(&s.name);}
            if side!="RIGHT"{out.left.insert(s.name.clone());}
            if side!="LEFT"{out.right.insert(s.name.clone());}
        }else{
            // The upstream first neighboring strip on the same channel touching
            // the selected strip's left/right handle. Selection flags are only
            // promoted after this pass; prevent accidental recursive selection.
            if side!="RIGHT_NEIGHBOR"{
                if let Some(n)=tl.strips.iter().find(|n|n.name!=s.name&&n.channel==s.channel&&n.frame_end()==s.frame_start){
                    if !selection.strips.contains(&n.name){out.right.insert(n.name.clone());}
                }
            }
            if side!="LEFT_NEIGHBOR"{
                if let Some(n)=tl.strips.iter().find(|n|n.name!=s.name&&n.channel==s.channel&&n.frame_start==s.frame_end()){
                    if !selection.strips.contains(&n.name){out.left.insert(n.name.clone());}
                }
            }
        }
    }
    out.strips.extend(out.left.iter().cloned());
    out.strips.extend(out.right.iter().cloned());
    Ok(out)
}


pub fn select_all(tl:&SequenceTimeline, selection:&HandleSelection,action:&str)->Result<HandleSelection,String>{
    let mut names=BTreeSet::new();
    for s in &tl.strips {
        bounds(s)?;
        if s.name.is_empty() || !names.insert(s.name.clone()){return Err("Invalid/duplicate strip name".into())}
    }
    if !selection.strips.is_subset(&names)||!selection.left.is_subset(&selection.strips)||!selection.right.is_subset(&selection.strips){
        return Err("Stale/inconsistent handle selection".into())
    }
    let action=if action=="TOGGLE"{if selection.strips.is_empty(){"SELECT"}else{"DESELECT"}}else{action};
    let strips=match action{
        "SELECT"=>names,
        "DESELECT"=>BTreeSet::new(),
        "INVERT"=>names.difference(&selection.strips).cloned().collect(),
        _=>return Err("Invalid select_all action".into())
    };
    Ok(HandleSelection{strips,left:BTreeSet::new(),right:BTreeSet::new()})
}

#[cfg(test)]
mod tests {
    use super::*;
    fn s(name: &str, ch: u32, start: i32) -> Strip {
        Strip {name:name.into(),kind:StripKind::Color,channel:ch,frame_start:start,frame_duration:10,
            opacity:0.75,source_ref:"color:0.2,0.4,0.6".into(),muted:false,locked:false}
    }
    #[test]
    fn move_two_preserves_sources_and_reuses_suffix_increment() {
        let mut t=SequenceTimeline::new(24.);t.strips.extend([s("Color.001",1,1),s("Other",2,3)]);
        let r=duplicate_move(&t,&BTreeSet::from(["Color.001".into(),"Other".into()]),50,1).unwrap();
        assert_eq!(t.strips.len(),2);assert_eq!(r.timeline.strips.len(),4);
        for x in &r.timeline.strips[2..]{assert_eq!(x.opacity,0.75);assert!(x.frame_start>=51);}
        assert_eq!(r.copies["Color.001"],"Color.002");
    }
    #[test]
    fn touching_neighbors_same_channel_no_recursive_selection(){
        let mut t=SequenceTimeline::new(24.);t.strips.extend([s("L",1,1),s("C",1,11),s("R",1,21),s("Further",1,31),s("Other",2,21)]);
        let sel=HandleSelection{strips:BTreeSet::from(["C".into()]),left:BTreeSet::from(["C".into()]),right:BTreeSet::new()};
        let r=select_handles(&t,&sel,"BOTH_NEIGHBORS").unwrap();
        assert_eq!(r.strips,BTreeSet::from(["L".into(),"C".into(),"R".into()]));
        assert_eq!(r.left,BTreeSet::from(["C".into(),"R".into()]));
        assert_eq!(r.right,BTreeSet::from(["L".into()]));
    }
    #[test]
    fn overlap_and_invalid_indices_leave_input_unchanged() {
        let mut t=SequenceTimeline::new(24.);t.strips.push(s("A",1,1));
        let before=t.strips[0].clone();
        let names=BTreeSet::from(["A".into()]);
        assert!(duplicate_move(&t,&names,0,0).is_err());
        assert!(duplicate_move(&t,&names,3,-1).is_err());
        assert!(duplicate_move(&t,&names,i32::MAX,0).is_err());
        assert_eq!(t.strips.len(),1);assert_eq!(t.strips[0].name,before.name);assert_eq!(t.strips[0].frame_start,before.frame_start);
    }
}

