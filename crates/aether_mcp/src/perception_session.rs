use crate::bridge::BlenderBridgeConfig;
use aether_core::AetherError;
use serde_json::{json,Value};
use std::{fs, sync::atomic::{AtomicU64,Ordering},io::{BufRead,BufReader,Read,Write},path::{Path,Component},process::{Child,ChildStdin,ChildStdout,Command,Stdio},sync::mpsc::{self,Receiver,SyncSender},thread,time::{Duration,Instant}};
static NEXT_EXPORT:AtomicU64=AtomicU64::new(0);
const TIMEOUT:Duration=Duration::from_secs(90);
const MAX_RESPONSE:usize=8*1024*1024;
const MAX_REQUEST:usize=1024*1024;
fn invalid(s:impl Into<String>)->AetherError{AetherError::InvalidInput(s.into())}
fn bridge(s:impl Into<String>)->AetherError{AetherError::BridgeError(s.into())}
pub struct PerceptionSession {child:Child,stdin:ChildStdin,rx:Receiver<Result<Value,String>>,session_id:String,allow_repair:bool,next_id:u64,closed:bool}
impl PerceptionSession {
    pub fn open(repo:&Path,cfg:&BlenderBridgeConfig,relative:&str,allow_repair:bool)->Result<Self,AetherError>{
        let rel=Path::new(relative);
        if rel.is_absolute()||rel.components().any(|c|!matches!(c,Component::Normal(_)))||rel.extension().and_then(|v|v.to_str())!=Some("blend"){return Err(invalid("workspace-relative .blend required"));}
        let root=repo.canonicalize().map_err(|e|bridge(format!("repo: {e}")))?;
        let blend=root.join(rel).canonicalize().map_err(|e|bridge(format!("blend: {e}")))?;
        let meta=blend.metadata().map_err(|e|bridge(e.to_string()))?;
        if !blend.starts_with(&root)||!meta.is_file()||meta.len()>1<<30{return Err(invalid("blend outside root or exceeds 1 GiB"));}
        let script=root.join("blender_adapter/perception_session.py").canonicalize().map_err(|e|bridge(e.to_string()))?;
        if !script.starts_with(&root)||!script.is_file(){return Err(invalid("invalid session script"));}
        let mut cmd=Command::new(&cfg.blender_exe);
        cmd.args(["--background","--factory-startup","--disable-autoexec","--python-exit-code","1","--threads","2"]).arg(&blend).arg("--python").arg(&script).arg("--");
        if allow_repair{cmd.arg("--allow-repair");}
        let mut child=cmd.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().map_err(|e|bridge(e.to_string()))?;
        let (stdin,stdout)=match (child.stdin.take(),child.stdout.take()){
            (Some(i),Some(o))=>(i,o),_=>{let _=child.kill();let _=child.wait();return Err(bridge("child pipe unavailable"))}
        };
        let (tx,rx)=mpsc::sync_channel(4);thread::spawn(move||responses(stdout,tx));
        let mut s=Self{child,stdin,rx,session_id:String::new(),allow_repair,next_id:1,closed:false};
        let ping=s.round_trip(json!({"method":"ping"}))?;
        let sid=ping.get("session_id").and_then(Value::as_str).filter(|a|!a.is_empty()).ok_or_else(||bridge("missing session id"))?;
        if ping.get("allow_repair").and_then(Value::as_bool)!=Some(allow_repair){return Err(bridge("repair flag mismatch"));}
        s.session_id=sid.to_owned();Ok(s)
    }
    pub fn id(&self)->&str{&self.session_id}
    pub fn may_repair(&self)->bool{self.allow_repair}
    pub fn capture(&mut self,expected:&str,requests:&Value)->Result<Value,AetherError>{
        if self.session_id!=expected{return Err(invalid("stale session id"));}
        self.round_trip(json!({"method":"capture","session_id":self.session_id,"requests":requests})).and_then(|v|v.get("result").cloned().ok_or_else(||bridge("missing capture result")))
    }
    pub fn sample_frames(&mut self,expected:&str,frames:&Value,requests:&Value)->Result<Value,AetherError>{
        if self.session_id!=expected{return Err(invalid("stale session id"));}
        self.round_trip(json!({"method":"sample.frames","session_id":self.session_id,"frames":frames,"requests":requests})).and_then(|v|v.get("result").cloned().ok_or_else(||bridge("missing animation result")))
    }
    pub fn deformation(&mut self,expected:&str,params:&Value)->Result<Value,AetherError>{
        if self.session_id!=expected{return Err(invalid("stale session id"));}
        self.round_trip(json!({"method":"diagnostic.deformation","session_id":self.session_id,"params":params})).and_then(|v|v.get("result").cloned().ok_or_else(||bridge("missing deformation result")))
    }
    pub fn trace_modifiers(&mut self,expected:&str,params:&Value)->Result<Value,AetherError>{
        if self.session_id!=expected{return Err(invalid("stale session id"));}
        self.round_trip(json!({"method":"diagnostic.modifier_trace","session_id":self.session_id,"params":params})).and_then(|v|v.get("result").cloned().ok_or_else(||bridge("missing trace result")))
    }
    pub fn repair(&mut self,expected:&str,params:&Value)->Result<Value,AetherError>{
        if self.session_id!=expected||!self.allow_repair{return Err(invalid("repair disabled or stale session"));}
        let method=match params.get("kind").and_then(Value::as_str){None|Some("vertex")=>"repair.move_source_vertices",Some("strand")=>"repair.move_source_strands",Some("material_socket")=>"repair.set_material_socket",Some("component")=>"repair.move_component",Some("image_pixels")=>"repair.edit_image_pixels",Some("image_pack")=>"repair.pack_image",Some("shape_key")=>"repair.edit_shape_key",Some("particle_settings")=>"repair.particle_settings",_=>return Err(invalid("unsupported repair kind"))};
        self.round_trip(json!({"method":method,"session_id":self.session_id,"params":params})).and_then(|v|v.get("result").cloned().ok_or_else(||bridge("missing repair result")))
    }
    pub fn export_copy(&mut self,repo:&Path,expected:&str)->Result<Value,AetherError>{
        if self.session_id!=expected||!self.allow_repair{return Err(invalid("copy export disabled or stale session"));}
        let root=repo.canonicalize().map_err(|e|bridge(e.to_string()))?;
        let target=root.join("target").canonicalize().map_err(|e|bridge(e.to_string()))?;
        if !target.starts_with(&root){return Err(invalid("target outside workspace"));}
        let requested=target.join("aether_perception_exports");
        match fs::create_dir(&requested){Ok(())=>{},Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>{},Err(e)=>return Err(bridge(e.to_string()))}
        let base=requested.canonicalize().map_err(|e|bridge(e.to_string()))?;
        if base.parent()!=Some(target.as_path())||!base.is_dir(){return Err(invalid("invalid export root"));}
        let dir=loop{let n=NEXT_EXPORT.fetch_add(1,Ordering::Relaxed);let p=base.join(format!("export-{}-{n}",std::process::id()));
            match fs::create_dir(&p){Ok(())=>break p,Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>continue,Err(e)=>return Err(bridge(e.to_string()))}};
        let dir=dir.canonicalize().map_err(|e|bridge(e.to_string()))?;
        if dir.parent()!=Some(base.as_path()){return Err(invalid("invalid export directory"));}
        let path=dir.join("scene.blend");
        let reply=self.round_trip(json!({"method":"export.copy","session_id":self.session_id,"output_path":path.to_string_lossy()}));
        let result=(||->Result<Value,AetherError>{
            let mut r=reply?.get("result").cloned().ok_or_else(||bridge("missing export result"))?;
            let meta=fs::symlink_metadata(&path).map_err(|e|bridge(e.to_string()))?;
            let canonical=path.canonicalize().map_err(|e|bridge(e.to_string()))?;
            if !meta.is_file()||canonical.parent()!=Some(dir.as_path())||meta.len()==0||meta.len()>1<<30||r.get("bytes").and_then(Value::as_u64)!=Some(meta.len())||r.get("source_unchanged").and_then(Value::as_bool)!=Some(true)||r.get("copy_saved").and_then(Value::as_bool)!=Some(true){return Err(bridge("export validation failed"));}
            for k in ["source_sha256","copy_sha256"]{if !r.get(k).and_then(Value::as_str).is_some_and(|s|s.len()==64&&s.bytes().all(|b|b.is_ascii_hexdigit())){return Err(bridge("invalid export SHA"));}}
            r["blend_relative"]=json!(canonical.strip_prefix(&root).map_err(|_|bridge("export outside workspace"))?.to_string_lossy().replace('\\',"/"));
            r["session_id"]=json!(self.session_id);Ok(r)
        })();
        if result.is_err(){let _=fs::remove_file(&path);let _=fs::remove_dir(&dir);}
        result
    }
    fn round_trip(&mut self,mut req:Value)->Result<Value,AetherError>{
        if self.closed{return Err(bridge("session closed"));}
        let id=self.next_id;self.next_id=self.next_id.checked_add(1).ok_or_else(||bridge("request id overflow"))?;req["id"]=json!(id);
        let mut bytes=serde_json::to_vec(&req).map_err(|e|invalid(e.to_string()))?;
        if bytes.len()>MAX_REQUEST{return Err(invalid("request exceeds 1 MiB"));}bytes.push(b'\n');
        if let Err(e)=self.stdin.write_all(&bytes).and_then(|_|self.stdin.flush()){self.kill();return Err(bridge(format!("stdin: {e}")));}
        match self.rx.recv_timeout(TIMEOUT){
            Ok(Ok(v))=>{if v.get("request_id").and_then(Value::as_u64)!=Some(id){self.kill();return Err(bridge("request id mismatch"));}
                if v.get("ok").and_then(Value::as_bool)!=Some(true){return Err(invalid(v.get("error").and_then(Value::as_str).unwrap_or("session command refused")));}Ok(v)}
            Ok(Err(e))=>{self.kill();Err(bridge(e))}
            Err(e)=>{self.kill();Err(bridge(format!("session wait: {e}")))}
        }
    }
    pub fn close(&mut self){if self.closed{return;}let _=self.round_trip(json!({"method":"close","session_id":self.session_id}));let start=Instant::now();while !self.closed&&start.elapsed()<Duration::from_secs(2){if matches!(self.child.try_wait(),Ok(Some(_))){self.closed=true;break;}thread::sleep(Duration::from_millis(50));}self.kill();}
    fn kill(&mut self){if !self.closed{let _=self.child.kill();let _=self.child.wait();self.closed=true;}}
}
impl Drop for PerceptionSession{fn drop(&mut self){self.kill();}}
fn responses(stdout:ChildStdout,tx:SyncSender<Result<Value,String>>){
    let mut reader=BufReader::new(stdout);
    loop {let mut line=Vec::new();let read=(&mut reader).take(MAX_RESPONSE as u64+1).read_until(b'\n',&mut line);
        match read{Ok(0)=>break,Ok(n) if n>MAX_RESPONSE=>{let _=tx.send(Err("response line exceeds 8 MiB".into()));break;}Ok(_)=>{},Err(e)=>{let _=tx.send(Err(e.to_string()));break;}}
        if let Some(payload)=line.strip_prefix(b"AETHER_JSON "){
            match serde_json::from_slice::<Value>(payload){Ok(v)=>if tx.send(Ok(v)).is_err(){break;},Err(e)=>{let _=tx.send(Err(e.to_string()));break;}}
        }
    }
}
