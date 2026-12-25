//! Temporary subprocess bridge to Blender 5.2.2 LTS executable via `blender_adapter/aether_bridge.py`.
//!
//! Marked explicitly as `blender_bridge_temporary` in every output — NEVER claimed as pure Rust port.

use aether_core::AetherError;
use aether_geometry::{Face, Mesh};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

#[derive(Debug, Clone)]
pub struct BlenderBridgeConfig {
    pub blender_exe: PathBuf,
    pub adapter_script: PathBuf,
}

impl BlenderBridgeConfig {
    pub fn discover(repo_root: &Path) -> Self {
        let default_win = PathBuf::from(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe");
        let blender_exe = if let Ok(env_p) = std::env::var("AETHER_BLENDER_EXE") {
            PathBuf::from(env_p)
        } else if default_win.exists() {
            default_win
        } else {
            PathBuf::from("blender")
        };
        let adapter_script = repo_root.join("blender_adapter").join("aether_bridge.py");
        Self { blender_exe, adapter_script }
    }

    pub fn is_available(&self) -> bool {
        self.blender_exe.exists() && self.adapter_script.exists()
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeMeshData {
    pub name: String,
    pub vertices: Vec<[f64; 3]>,
    pub edges: Vec<[u32; 2]>,
    pub faces: Vec<Face>,
    pub vertex_count: usize,
    pub edge_count: usize,
    pub face_count: usize,
}

impl BridgeMeshData {
    pub fn to_aether_mesh(&self) -> Mesh {
        let mut m = Mesh::new(&self.name, self.vertices.clone(), self.faces.clone());
        m.edges = self.edges.clone();
        m
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeObjectSnapshot {
    pub name: String,
    #[serde(rename = "type")]
    pub obj_type: String,
    pub location: [f64; 3],
    pub rotation_euler: [f64; 3],
    pub scale: [f64; 3],
    pub dimensions: [f64; 3],
    pub world_bbox_corners: Vec<[f64; 3]>,
    pub source_mesh: BridgeMeshData,
    pub evaluated_mesh: BridgeMeshData,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BridgeSceneSnapshot {
    pub backend: String,
    pub blender_version: String,
    pub build_hash: String,
    pub scene_name: String,
    pub frame: f64,
    pub objects: Vec<BridgeObjectSnapshot>,
    #[serde(default)]
    pub saved_blend: Option<String>,
}

pub fn run_bridge_command(
    cfg: &BlenderBridgeConfig,
    blend_file: Option<&Path>,
    cmd_name: &str,
    params: &serde_json::Value,
) -> Result<BridgeSceneSnapshot, AetherError> {
    if !cfg.adapter_script.exists() {
        return Err(AetherError::BridgeError(format!(
            "Adapter script missing: {}",
            cfg.adapter_script.display()
        )));
    }
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let out_file = std::env::temp_dir().join(format!(
        "aether_bridge_{}_{}.json", std::process::id(), NEXT.fetch_add(1,Ordering::Relaxed)
    ));
    let mut cmd = Command::new(&cfg.blender_exe);
    cmd.args(["--background","--factory-startup","--disable-autoexec","--python-exit-code","1"]);
    if let Some(bf) = blend_file {
        let path=bf.canonicalize().map_err(|e|AetherError::BridgeError(e.to_string()))?;
        cmd.arg(path);
    }
    cmd.arg("--python")
        .arg(&cfg.adapter_script)
        .arg("--")
        .arg(cmd_name)
        .arg(params.to_string())
        .arg(&out_file);

    let output = cmd
        .output()
        .map_err(|e| AetherError::BridgeError(format!("Failed to launch Blender: {e}")))?;
    if !output.status.success() {
        let _ = fs::remove_file(&out_file);
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(AetherError::BridgeError(format!(
            "Blender exited {}: stdout={stdout} stderr={stderr}",
            output.status
        )));
    }
    let raw = fs::read_to_string(&out_file)
        .map_err(|e| AetherError::BridgeError(format!("Missing bridge output JSON: {e}")))?;
    let _ = fs::remove_file(&out_file);
    serde_json::from_str(&raw)
        .map_err(|e| AetherError::BridgeError(format!("Invalid bridge JSON: {e}")))
}
