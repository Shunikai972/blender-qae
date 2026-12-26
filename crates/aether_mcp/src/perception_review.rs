use crate::bridge::BlenderBridgeConfig;
use aether_core::AetherError;
use serde_json::{Value,json};
use std::{fs::{self,OpenOptions},io::Write,path::{Path,PathBuf,Component},process::{Command,Stdio},time::{Duration,Instant},thread,sync::atomic::{AtomicU64,Ordering}};
static NEXT:AtomicU64=AtomicU64::new(0);
const MAX_PNG:u64=8*1024*1024;
fn invalid(s:impl Into<String>)->AetherError{AetherError::InvalidInput(s.into())}
fn bridge(s:impl Into<String>)->AetherError{AetherError::BridgeError(s.into())}
struct Output{dir:PathBuf,spec:PathBuf,png:PathBuf,mask:PathBuf,report:PathBuf,keep:bool}
impl Drop for Output{
 fn drop(&mut self){let _=fs::remove_file(&self.spec);if !self.keep{let _=fs::remove_file(&self.png);let _=fs::remove_file(&self.mask);let _=fs::remove_file(&self.report);for n in ["Depth","Position","Normal","UV","Diffuse","Glossy","Material","Probe0","Probe1","Probe2","Probe3","Probe4","Probe5","Probe6","Probe7"]{let _=fs::remove_file(self.dir.join(format!("surface{n}.exr")));}let _=fs::remove_dir(&self.dir);}}
}
fn review_root(repo:&Path)->Result<PathBuf,AetherError>{
 let target=repo.join("target").canonicalize().map_err(|e|bridge(format!("target: {e}")))?;
 if !target.starts_with(repo){return Err(invalid("target outside workspace"));}
 let requested=target.join("aether_perception_reviews");
 match fs::create_dir(&requested){Ok(())=>{},Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>{},Err(e)=>return Err(bridge(e.to_string()))}
 let root=requested.canonicalize().map_err(|e|bridge(e.to_string()))?;
 if !root.starts_with(&target)||!root.is_dir(){return Err(invalid("review output root outside target"));}
 Ok(root)
}
pub fn render(repo:&Path,cfg:&BlenderBridgeConfig,relative:&str,spec:&Value)->Result<Value,AetherError>{
 let rel=Path::new(relative);
 if rel.is_absolute()||rel.components().any(|c|!matches!(c,Component::Normal(_)))||rel.extension().and_then(|v|v.to_str())!=Some("blend"){return Err(invalid("workspace-relative .blend required"));}
 let root=repo.canonicalize().map_err(|e|bridge(e.to_string()))?;
 let blend=root.join(rel).canonicalize().map_err(|e|bridge(e.to_string()))?;
 let m=blend.metadata().map_err(|e|bridge(e.to_string()))?;
 if !blend.starts_with(&root)||!m.is_file()||m.len()>1<<30{return Err(invalid("blend outside root or exceeds 1 GiB"));}
 let script=root.join("blender_adapter/perception_render_cli.py").canonicalize().map_err(|e|bridge(e.to_string()))?;
 if !script.starts_with(&root)||!script.is_file(){return Err(invalid("invalid render helper"));}
 let bytes=serde_json::to_vec(spec).map_err(|e|invalid(e.to_string()))?;
 if bytes.len()>65536{return Err(invalid("render spec budget exceeded"));}
 let base=review_root(&root)?;
 let dir=loop{let n=NEXT.fetch_add(1,Ordering::Relaxed);let p=base.join(format!("review-{}-{n}",std::process::id()));
  match fs::create_dir(&p){Ok(())=>break p,Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>continue,Err(e)=>return Err(bridge(e.to_string()))}};
 let dir=dir.canonicalize().map_err(|e|bridge(e.to_string()))?;
 if !dir.starts_with(&base){return Err(invalid("review directory moved"));}
 let mut output=Output{spec:dir.join("spec.json"),png:dir.join("review.png"),mask:dir.join("object-masktarget.png"),report:dir.join("report.json"),dir,keep:false};
 let mut file=OpenOptions::new().write(true).create_new(true).open(&output.spec).map_err(|e|bridge(e.to_string()))?;
 file.write_all(&bytes).map_err(|e|bridge(e.to_string()))?;drop(file);
 let mut child=Command::new(&cfg.blender_exe).args(["--background","--factory-startup","--disable-autoexec","--python-exit-code","1","--threads","2"]).arg(blend).arg("--python").arg(script).arg("--").arg(&output.spec).arg(&output.png).arg(&output.report)
  .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e|bridge(e.to_string()))?;
 let started=Instant::now();
 loop{match child.try_wait(){Ok(Some(s)) if s.success()=>break,Ok(Some(s))=>return Err(bridge(format!("Blender review failed: {s}"))),
  Ok(None) if started.elapsed()<Duration::from_secs(180)=>thread::sleep(Duration::from_millis(100)),
  _=>{let _=child.kill();let _=child.wait();return Err(bridge("Blender review timed out or unavailable"));}}}
 let meta=fs::symlink_metadata(&output.report).map_err(|e|bridge(e.to_string()))?;
 if !meta.is_file()||meta.len()>1024*1024{return Err(bridge("invalid review report"));}
 let mut report:Value=serde_json::from_slice(&fs::read(&output.report).map_err(|e|bridge(e.to_string()))?).map_err(|e|bridge(e.to_string()))?;
 if report.get("backend").and_then(Value::as_str)!=Some("blender_official"){return Err(bridge("invalid review backend"));}
 let png=output.png.strip_prefix(&root).map_err(|_|bridge("invalid PNG output path"))?;
 let png_rel=png.to_string_lossy().replace('\\',"/");
 let checked=read_png(&root,&png_rel)?;
 report["image_relative"]=json!(png_rel);
 report["image_bytes"]=json!(checked.len());
 report["image_mime_type"]=json!("image/png");
 report["report_relative"]=json!(output.report.strip_prefix(&root).map_err(|_|bridge("invalid report path"))?.to_string_lossy().replace('\\',"/"));
 if spec.get("target_mask").and_then(Value::as_bool)==Some(true){
  if !report.get("target_mask").is_some_and(Value::is_object){return Err(bridge("target mask requested but report missing"));}
  let mask=output.mask.strip_prefix(&root).map_err(|_|bridge("invalid target mask output path"))?.to_string_lossy().replace('\\',"/");
  let bytes=read_png(&root,&mask)?;
  report["target_mask"]["image_relative"]=json!(mask);
  report["target_mask"]["image_bytes"]=json!(bytes.len());
  report["target_mask"]["image_mime_type"]=json!("image/png");
 }else if report.get("target_mask").is_some_and(|v|!v.is_null()){return Err(bridge("unexpected target mask report"));}
 output.keep=true;Ok(report)
}
pub fn read_png(repo:&Path,relative:&str)->Result<Vec<u8>,AetherError>{
 let rel=Path::new(relative);
 if rel.is_absolute()||rel.components().any(|c|!matches!(c,Component::Normal(_)))||rel.extension().and_then(|v|v.to_str())!=Some("png"){return Err(invalid("invalid review PNG path"));}
 let root=repo.canonicalize().map_err(|e|bridge(e.to_string()))?;
 let base=review_root(&root)?;let path=root.join(rel).canonicalize().map_err(|e|bridge(e.to_string()))?;
 let m=path.metadata().map_err(|e|bridge(e.to_string()))?;
 if !path.starts_with(&base)||!m.is_file()||m.len()>MAX_PNG{return Err(invalid("review image outside output root or over image budget"));}
 let bytes=fs::read(path).map_err(|e|bridge(e.to_string()))?;
 if bytes.len() as u64>MAX_PNG||!bytes.starts_with(b"\x89PNG\r\n\x1a\n"){return Err(bridge("invalid PNG header or size"));}
 Ok(bytes)
}
pub fn encode_base64(bytes:&[u8])->String{
 const ALPHABET:&[u8;64]=b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
 let mut out=String::with_capacity((bytes.len()+2)/3*4);
 for chunk in bytes.chunks(3){
  let a=chunk[0] as usize;let b=chunk.get(1).copied().unwrap_or(0) as usize;let c=chunk.get(2).copied().unwrap_or(0) as usize;
  out.push(ALPHABET[a>>2] as char);out.push(ALPHABET[((a&3)<<4)|(b>>4)] as char);
  out.push(if chunk.len()>1{ALPHABET[((b&15)<<2)|(c>>6)] as char}else{'='});
  out.push(if chunk.len()>2{ALPHABET[c&63] as char}else{'='});
 }out
}
#[cfg(test)]
mod tests{
 #[test]fn base64_padding(){for (input,expected) in [(b"".as_slice(),""),(b"f".as_slice(),"Zg=="),(b"fo".as_slice(),"Zm8="),(b"foo".as_slice(),"Zm9v")]{assert_eq!(super::encode_base64(input),expected);}}
}

pub fn describe(repo:&Path,name:Option<&str>,offset:usize,limit:usize)->Result<Value,AetherError>{
 if !(1..=128).contains(&limit){return Err(invalid("invalid methods page"));}
 let root=repo.canonicalize().map_err(|e|bridge(e.to_string()))?;
 let path=root.join("blender_adapter/perception_methods.json").canonicalize().map_err(|e|bridge(e.to_string()))?;
 if !path.starts_with(&root)||!path.is_file()||path.metadata().map_err(|e|bridge(e.to_string()))?.len()>1024*1024{return Err(invalid("method manifest path or size invalid"));}
 let v:Value=serde_json::from_slice(&fs::read(path).map_err(|e|bridge(e.to_string()))?).map_err(|e|bridge(e.to_string()))?;
 if v.get("schema").and_then(Value::as_str)!=Some("aether.blender.perception.methods.v1"){return Err(bridge("invalid manifest schema"));}
 let m=v.get("methods").and_then(Value::as_object).ok_or_else(||bridge("manifest methods missing"))?;
 if let Some(name)=name{let mut result=m.get(name).cloned().ok_or_else(||invalid("unknown method"))?;result["method"]=json!(name);return Ok(result);}
 let mut keys:Vec<_>=m.keys().collect();keys.sort();
 let rows:Vec<Value>=keys.iter().skip(offset).take(limit).map(|name|json!({"method":name,"description":m[*name].get("description")})).collect();
 Ok(json!({"total":keys.len(),"offset":offset,"next_offset":if offset.saturating_add(rows.len())<keys.len(){Some(offset+rows.len())}else{None},"methods":rows,
  "object_selector":"object_uid or exact object_name; object UID is session-local"}))
}
