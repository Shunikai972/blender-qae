use crate::bridge::BlenderBridgeConfig;
use aether_core::AetherError;
use serde_json::Value;
use std::{
    ffi::OsStr,
    fs::{self, OpenOptions},
    io::Write,
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
    sync::atomic::{AtomicU64, Ordering},
    thread,
    time::{Duration, Instant},
};
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);
fn invalid(message: impl Into<String>) -> AetherError { AetherError::InvalidInput(message.into()) }
fn bridge(message: impl Into<String>) -> AetherError { AetherError::BridgeError(message.into()) }
struct Cleanup { dir: PathBuf, requests: PathBuf, report: PathBuf }
impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.requests);
        let _ = fs::remove_file(&self.report);
        let _ = fs::remove_dir(&self.dir);
    }
}
pub fn capture(repo_root: &Path, cfg: &BlenderBridgeConfig, blend_relative: &str, requests: &Value) -> Result<Value, AetherError> {
    let relative = Path::new(blend_relative);
    if relative.is_absolute()
        || relative.components().any(|c| !matches!(c, Component::Normal(_)))
        || relative.extension() != Some(OsStr::new("blend"))
    {
        return Err(invalid("blend_relative must be a relative .blend path with normal components only"));
    }
    let root = fs::canonicalize(repo_root).map_err(|e| bridge(format!("cannot canonicalize repo root: {e}")))?;
    let blend = fs::canonicalize(root.join(relative)).map_err(|e| bridge(format!("cannot canonicalize blend: {e}")))?;
    let meta = fs::metadata(&blend).map_err(|e| bridge(format!("cannot inspect blend: {e}")))?;
    if !blend.starts_with(&root) || !meta.is_file() || meta.len() > (1 << 30) {
        return Err(invalid("blend must be a regular file inside repo_root and at most 1 GiB"));
    }
    let cli = fs::canonicalize(root.join("blender_adapter/perception_cli.py")).map_err(|e|bridge(format!("perception CLI unavailable: {e}")))?;
    if !cli.starts_with(&root) || !cli.is_file(){return Err(invalid("invalid perception CLI"));}
    let array = requests.as_array().ok_or_else(|| invalid("requests must be an array"))?;
    if array.is_empty() || array.len() > 64 { return Err(invalid("requests array must have 1..64 entries")); }
    for request in array {
        let method = request.get("method").and_then(Value::as_str).ok_or_else(|| invalid("each request needs a method"))?;
        if !matches!(method, "scene.list" | "mesh.page" | "curves.page" | "curves.attachment" | "material.page" | "mesh.attributes" | "mesh.weights" | "rig.page" | "mesh.nearest" | "mesh.neighborhood" | "mesh.shape_keys" | "material.image_samples" | "geometry_nodes.page" | "material.trace" | "particles.page" | "instances.page" | "pointcloud.page" | "camera.project" | "camera.raycast_pixels" | "mesh.uv_overlaps" | "mesh.self_intersections" | "mesh.texture_corners" | "mesh.components" | "material.socket_state" | "material.image_state" | "mesh.shape_state" | "particles.summary" | "particles.settings_state" | "scene.bounds" | "scene.nearby" | "mesh.material_audit" | "mesh.topology_report" | "mesh.qa" | "camera.visibility_grid" | "mesh.edge_profile" | "perception.methods") {
            return Err(invalid("request method is not whitelisted"));
        }
    }
    let request_json = serde_json::to_vec(requests).map_err(|e| bridge(format!("cannot serialize requests: {e}")))?;
    if request_json.len() > (1 << 20) { return Err(invalid("requests JSON exceeds 1 MiB")); }
    let base = std::env::temp_dir();
    let (dir, request_path, report_path) = loop {
        let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let dir = base.join(format!("aether-perception-{}-{id}", std::process::id()));
        match fs::create_dir(&dir) {
            Ok(()) => break (dir.clone(), dir.join("requests.json"), dir.join("report.json")),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(bridge(format!("cannot create temporary directory: {e}"))),
        }
    };
    let _cleanup = Cleanup { dir: dir.clone(), requests: request_path.clone(), report: report_path.clone() };
    let mut file = OpenOptions::new().write(true).create_new(true).open(&request_path)
        .map_err(|e| bridge(format!("cannot create requests.json: {e}")))?;
    file.write_all(&request_json).map_err(|e| bridge(format!("cannot write requests.json: {e}")))?;
    drop(file);
    let mut child = Command::new(&cfg.blender_exe)
        .args(["--background", "--factory-startup", "--disable-autoexec", "--python-exit-code", "1", "--threads", "2"])
        .arg(&blend).arg("--python").arg(&cli).arg("--").arg(&request_path).arg(&report_path)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null())
        .spawn().map_err(|e| bridge(format!("cannot spawn Blender: {e}")))?;
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() >= Duration::from_secs(90) => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(bridge("Blender perception capture timed out"));
            }
            Ok(None) => thread::sleep(Duration::from_millis(100)),
            Err(e) => {let _=child.kill();let _=child.wait();return Err(bridge(format!("cannot poll Blender: {e}")));},
        }
    };
    if !status.success() { return Err(bridge(format!("Blender perception capture failed: {status}"))); }
    let report_meta = fs::symlink_metadata(&report_path).map_err(|e| bridge(format!("cannot inspect Blender report: {e}")))?;
    if !report_meta.is_file() || report_meta.len() > (8 << 20) {
        return Err(bridge("Blender report is not a regular file of at most 8 MiB"));
    }
    let bytes = fs::read(&report_path).map_err(|e| bridge(format!("cannot read Blender report: {e}")))?;
    if bytes.len()>(8<<20) {return Err(bridge("report exceeds byte cap"));}
    let report: Value = serde_json::from_slice(&bytes).map_err(|e| bridge(format!("invalid Blender report JSON: {e}")))?;
    if report.get("schema").and_then(Value::as_str) != Some("aether.blender.perception.v1")
        || report.get("backend").and_then(Value::as_str) != Some("blender_official")
    {
        return Err(bridge("Blender report has invalid schema or backend"));
    }
    Ok(report)
}

/// Export a selected mesh via real official Blender into a private temporary file,
/// analyze it locally in Rust, and return a bounded report instead of raw geometry.
pub fn audit(repo_root:&Path,cfg:&BlenderBridgeConfig,relative:&str,spec:&Value,offset:usize,limit:usize,area_epsilon:f64,edge_epsilon:f64)->Result<Value,AetherError>{
    let rel=Path::new(relative);
    if rel.is_absolute()||rel.components().any(|c|!matches!(c,Component::Normal(_)))||rel.extension()!=Some(OsStr::new("blend")){return Err(invalid("workspace-relative .blend required"));}
    let root=fs::canonicalize(repo_root).map_err(|e|bridge(e.to_string()))?;
    let blend=fs::canonicalize(root.join(rel)).map_err(|e|bridge(e.to_string()))?;
    let meta=blend.metadata().map_err(|e|bridge(e.to_string()))?;
    if !blend.starts_with(&root)||!meta.is_file()||meta.len()>1<<30{return Err(invalid("blend outside root or exceeds 1 GiB"));}
    let script=fs::canonicalize(root.join("blender_adapter/perception_audit_cli.py")).map_err(|e|bridge(e.to_string()))?;
    if !script.starts_with(&root)||!script.is_file(){return Err(invalid("invalid audit script"));}
    let bytes=serde_json::to_vec(spec).map_err(|e|invalid(e.to_string()))?;
    if bytes.len()>65536{return Err(invalid("spec budget exceeded"));}
    let dir=loop{let id=TEMP_COUNTER.fetch_add(1,Ordering::Relaxed);let p=std::env::temp_dir().join(format!("aether-audit-{}-{id}",std::process::id()));
        match fs::create_dir(&p){Ok(())=>break p,Err(e) if e.kind()==std::io::ErrorKind::AlreadyExists=>continue,Err(e)=>return Err(bridge(e.to_string()))}};
    let requests=dir.join("requests.json");let report=dir.join("report.json");
    let _cleanup=Cleanup{dir,requests:requests.clone(),report:report.clone()};
    let mut f=OpenOptions::new().write(true).create_new(true).open(&requests).map_err(|e|bridge(e.to_string()))?;
    f.write_all(&bytes).map_err(|e|bridge(e.to_string()))?;drop(f);
    let mut child=Command::new(&cfg.blender_exe).args(["--background","--factory-startup","--disable-autoexec","--python-exit-code","1","--threads","2"]).arg(blend).arg("--python").arg(script).arg("--").arg(requests).arg(&report)
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().map_err(|e|bridge(e.to_string()))?;
    let start=Instant::now();
    loop{match child.try_wait(){Ok(Some(s)) if s.success()=>break,Ok(Some(s))=>return Err(bridge(format!("Blender audit capture failed: {s}"))),
        Ok(None) if start.elapsed()<Duration::from_secs(120)=>thread::sleep(Duration::from_millis(100)),
        _=>{let _=child.kill();let _=child.wait();return Err(bridge("Blender audit capture timed out or unavailable"));}}}
    let meta=fs::symlink_metadata(&report).map_err(|e|bridge(e.to_string()))?;
    if !meta.is_file()||meta.len()>256*1024*1024{return Err(bridge("audit input cap exceeded"));}
    let data=fs::read(report).map_err(|e|bridge(e.to_string()))?;
    if spec.get("pair").is_some(){crate::perception_audit::analyze_pair(&data)}else{crate::perception_audit::analyze(&data,offset,limit,area_epsilon,edge_epsilon)}
}
