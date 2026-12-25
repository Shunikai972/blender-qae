//! Native VSE movie asset context: bounded AVI bytes, no external process or
//! audio decoding. Distinct from legacy fake Scene strips and from general VSE.
use aether_core::AetherError;
use aether_sequencer::{SequenceTimeline,Strip,StripKind};
use aether_sequencer::avi_w2::AviMovie;
use serde_json::{json,Value};
use std::collections::{BTreeMap,BTreeSet};
use std::io::Read;
use std::path::Path;
use std::fs::{self,File};
use std::sync::Arc;
const MAX_INPUT:usize=32*1024*1024;
const MAX_TOTAL_DECODED:usize=64*1024*1024;
#[derive(Clone,Debug,PartialEq,Eq)]
struct Asset{movie:Arc<AviMovie>,file:String,deinterlace:bool}
#[derive(Clone,Debug,Default,PartialEq,Eq)]
pub struct MovieRegistry{assets:BTreeMap<String,Asset>,next_id:u64}
#[derive(Clone,Debug)]
pub struct MovieAdd{pub timeline:SequenceTimeline,pub registry:MovieRegistry,pub name:String}
fn err(s:impl Into<String>)->AetherError{AetherError::InvalidInput(s.into())}
fn io_error(e:std::io::Error)->AetherError{AetherError::IoError(e.to_string())}
fn keys(p:&Value,allowed:&[&str])->Result<(),AetherError>{
    for k in p.as_object().ok_or_else(||err("Expected native movie argument object"))?.keys(){
        if !allowed.contains(&k.as_str()){return Err(err(format!("Unsupported movie parameter {k}")))}
    }Ok(())
}
fn bounds(s:&Strip)->Result<i32,AetherError>{
    if s.frame_duration<=0||!(1..=128).contains(&s.channel){return Err(err("Invalid VSE strip duration/channel"))}
    s.frame_start.checked_add(s.frame_duration).ok_or_else(||err("VSE frame overflow"))
}
fn validate(reg:&MovieRegistry,tl:&SequenceTimeline)->Result<BTreeSet<String>,AetherError>{
    if tl.strips.len()>100_000||!tl.fps.is_finite()||tl.fps<=0.0{return Err(err("Invalid or oversized native VSE timeline"))}
    let mut names=BTreeSet::new();let mut refs=BTreeSet::new();
    for s in &tl.strips{
        bounds(s)?;
        if s.name.is_empty()||!names.insert(s.name.clone())||!s.opacity.is_finite(){return Err(err("Duplicate or invalid VSE strip"))}
        if s.kind==StripKind::Movie{
            if !refs.insert(s.source_ref.clone())||!reg.assets.contains_key(&s.source_ref){
                return Err(err("Missing or shared native Movie asset binding"))
            }
        }
    }
    Ok(names)
}
pub(crate) fn workspace_avi_path(root:&Path,rel:&str)->Result<std::path::PathBuf,AetherError>{
    if rel.is_empty()||rel.contains('\0')||rel.contains(':'){return Err(err("Explicit workspace-relative AVI file path required"))}
    let root=fs::canonicalize(root).map_err(io_error)?;
    let path=fs::canonicalize(crate::ops_wave151::resolve_workspace_path(&root,rel)?).map_err(io_error)?;
    if !path.starts_with(&root)||!fs::metadata(&path).map_err(io_error)?.is_file(){return Err(err("Canonical movie path escapes workspace or is not regular file"))}
    if !path.extension().and_then(|s|s.to_str()).is_some_and(|s|s.eq_ignore_ascii_case("avi")){return Err(err("Only explicit binary AVI supported"))}
    Ok(path)
}
pub(crate) fn relative_avi(root:&Path,rel:&str)->Result<(AviMovie,String,std::path::PathBuf),AetherError>{
    let path=workspace_avi_path(root,rel)?;
    let mut f=File::open(&path).map_err(io_error)?.take((MAX_INPUT+1) as u64);
    let mut data=Vec::new();f.read_to_end(&mut data).map_err(io_error)?;
    if data.len()>MAX_INPUT{return Err(err("AVI exceeds workspace read byte budget"))}
    let name=Path::new(rel).file_stem().and_then(|s|s.to_str()).filter(|s|!s.is_empty()&&s.len()<=63).ok_or_else(||err("Invalid movie name"))?.to_owned();
    Ok((AviMovie::decode(&data).map_err(err)?,name,path))
}
fn unique_name(base:&str,used:&BTreeSet<String>)->Result<String,AetherError>{
    if !used.contains(base){return Ok(base.into())}
    let prefix=base.rsplit_once('.').filter(|(_,s)|s.len()>=3&&s.chars().all(|c|c.is_ascii_digit())).map_or(base,|(p,_)|p);
    for i in 1..=99999{
        let name=format!("{prefix}.{i:03}");
        if name.len()>63{return Err(err("Unique movie strip name too long"))}
        if !used.contains(&name){return Ok(name)}
    }
    Err(err("Movie name space exhausted"))
}
pub fn add(reg:&MovieRegistry,tl:&SequenceTimeline,root:&Path,p:&Value)->Result<MovieAdd,AetherError>{
    keys(p,&["filepath","name","frame_start","channel","sound","adjust_playback_rate","replace_sel","move_strips","overlap"])?;
    if p.get("sound").and_then(Value::as_bool)!=Some(false){
        return Err(err("Explicit sound:false required for supported silent AVI subset"))
    }
    for k in ["adjust_playback_rate","move_strips","overlap"]{
        if p.get(k).is_some_and(|v|v.as_bool()!=Some(false)){return Err(err(format!("{k} requires additional editor/runtime context")))}
    }
    if p.get("replace_sel").is_some_and(|v|v.as_bool()!=Some(true)){
        return Err(err("Only explicit replacement selection supported for movie import"))
    }
    let rel=p.get("filepath").and_then(Value::as_str).ok_or_else(||err("No headless implementation: explicit workspace AVI filepath required"))?;
    let frame=p["frame_start"].as_i64().and_then(|v|i32::try_from(v).ok()).filter(|v|(-1_048_574..=1_048_574).contains(v)).ok_or_else(||err("Explicit valid start frame required"))?;
    let channel=p["channel"].as_u64().filter(|v|(1..=128).contains(v)).ok_or_else(||err("Explicit channel 1..128 required"))? as u32;
    let used=validate(reg,tl)?;
    let (movie,stem,_)=relative_avi(root,rel)?;
    if (movie.fps()-tl.fps).abs()>1.0e-9{return Err(err("AVI frame rate must match timeline; implicit retiming unsupported"))}
    let source_frames=i32::try_from(movie.frame_count()).map_err(|_|err("Movie duration overflow"))?;
    let end=frame.checked_add(source_frames).ok_or_else(||err("Movie timeline overflow"))?;
    if tl.strips.iter().any(|s|s.channel==channel&&s.frame_start<end&&frame<s.frame_end()){
        return Err(err("Movie overlaps existing strip; native overlap shuffling not represented"))
    }
    let name=match p.get("name"){None=>stem,Some(v)=>v.as_str().filter(|s|!s.is_empty()&&s.len()<=63&&!s.contains('\0')).ok_or_else(||err("Invalid explicit movie strip name"))?.into()};
    let name=unique_name(&name,&used)?;
    // Only keep assets with live MovieStrip references in new history generation.
    let mut registry=reg.clone();
    registry.assets.retain(|id,_|tl.strips.iter().any(|s|s.kind==StripKind::Movie&&&s.source_ref==id));
    let bytes=registry.assets.values().map(|a|a.movie.decoded_bytes()).sum::<usize>();
    if registry.assets.len()>=8||bytes.checked_add(movie.decoded_bytes()).is_none_or(|v|v>MAX_TOTAL_DECODED){
        return Err(err("Native movie asset memory/count budget exceeded"))
    }
    registry.next_id=registry.next_id.checked_add(1).ok_or_else(||err("Native movie ID space exhausted"))?;
    let source=format!("native_movie:{}",registry.next_id);
    if registry.assets.contains_key(&source)||tl.strips.iter().any(|s|s.source_ref==source){
        return Err(err("Movie source identity collision"))
    }
    registry.assets.insert(source.clone(),Asset{movie:Arc::new(movie),file:rel.into(),deinterlace:false});
    let mut timeline=tl.clone();timeline.add_strip(Strip{name:name.clone(),kind:StripKind::Movie,channel,frame_start:frame,
        frame_duration:source_frames,opacity:1.0,source_ref:source,muted:false,locked:false});
    Ok(MovieAdd{timeline,registry,name})
}
pub fn deinterlace(reg:&MovieRegistry,tl:&SequenceTimeline,selected:&BTreeSet<String>)->Result<(MovieRegistry,usize),AetherError>{
    let names=validate(reg,tl)?;
    if !selected.is_subset(&names){return Err(err("Stale movie strip selection"))}
    let mut next=reg.clone();let mut changed=0usize;
    for s in tl.strips.iter().filter(|s|s.kind==StripKind::Movie&&selected.contains(&s.name)){
        let a=next.assets.get_mut(&s.source_ref).ok_or_else(||err("Movie asset context missing"))?;
        if !a.deinterlace{a.deinterlace=true;changed+=1;}
    }
    Ok((next,changed))
}
pub fn info(reg:&MovieRegistry,tl:&SequenceTimeline,selected:&BTreeSet<String>)->Result<Value,AetherError>{
    let names=validate(reg,tl)?;
    if !selected.is_subset(&names){return Err(err("Stale movie strip selection"))}
    let mut rows=Vec::new();
    for s in &tl.strips{
        let mut v=json!({"name":s.name,"kind":s.kind,"channel":s.channel,"frame_start":s.frame_start,"frame_end":s.frame_end(),
            "selected":selected.contains(&s.name),"muted":s.muted,"locked":s.locked,"use_deinterlace":Value::Null});
        if s.kind==StripKind::Movie{
            let a=&reg.assets[&s.source_ref];v["use_deinterlace"]=json!(a.deinterlace);
            v["movie"]=json!({"width":a.movie.width,"height":a.movie.height,"fps":a.movie.fps(),"source_frames":a.movie.frame_count(),"filepath":a.file});
        }
        rows.push(v);
    }
    rows.sort_by(|a,b|a["name"].as_str().cmp(&b["name"].as_str()));
    Ok(json!({"strips":rows,"backend":"rust_native","limits":"Native bounded silent uncompressed AVI assets, not general movie codecs"}))
}
pub fn frame(reg:&MovieRegistry,tl:&SequenceTimeline,p:&Value)->Result<Value,AetherError>{
    keys(p,&["strip","timeline_frame"])?;
    validate(reg,tl)?;
    let name=p["strip"].as_str().ok_or_else(||err("Explicit movie strip name required"))?;
    let s=tl.strips.iter().find(|s|s.name==name&&s.kind==StripKind::Movie).ok_or_else(||err("Native MovieStrip not found"))?;
    let a=&reg.assets[&s.source_ref];
    if s.frame_duration as usize!=a.movie.frame_count(){return Err(err("Trim/retimed source mapping requires additional context"))}
    let f=p["timeline_frame"].as_i64().and_then(|v|i32::try_from(v).ok()).ok_or_else(||err("Explicit integer timeline frame required"))?;
    if !s.is_active_at(f){return Err(err("Requested frame outside movie bounds"))}
    let i=(f-s.frame_start) as usize;
    let pixels=(a.movie.width as usize)*(a.movie.height as usize);
    if pixels>1_000_000{return Err(err("Frame response pixel budget exceeded"))}
    let bytes=a.movie.rgb_frame(i,a.deinterlace).map_err(err)?;
    let mut hex=String::with_capacity(bytes.len()*2);
    const DIGITS:&[u8;16]=b"0123456789abcdef";
    for b in bytes{hex.push(DIGITS[(b>>4) as usize] as char);hex.push(DIGITS[(b&15) as usize] as char);}
    Ok(json!({"strip":s.name,"timeline_frame":f,"source_frame":i,"width":a.movie.width,"height":a.movie.height,
        "pixel_format":"RGB24_BOTTOM_UP","rgb_hex":hex,"use_deinterlace":a.deinterlace,
        "backend":"rust_native","limits":"Raw decoded source strip pixels; no composite, color management, effects or retiming"}))
}

