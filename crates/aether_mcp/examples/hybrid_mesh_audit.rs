use aether_geometry::{diagnostics, diagnostics_topology, diagnostics_uv, Face, Mesh, TopologyGraph, UvLayer};
use serde::Deserialize;
use serde_json::{json, Value};
use std::{env, fs, process};

#[derive(Deserialize)]
struct Input {
    snapshot_id: String, object_uid: i64, stage: String, name: String,
    vertices: Vec<[f64; 3]>, edges: Vec<[u32; 2]>, faces: Vec<Face>,
    material_slots: Vec<String>, uv_layers: Vec<UvLayer>, expect_closed: bool,
    coordinate_space:String, unit_scale_length:f64,
}

fn main() { if let Err(e) = run() { eprintln!("hybrid_mesh_audit: {e}"); process::exit(2); } }

fn run() -> Result<(), String> {
    let path = env::args().nth(1).ok_or("usage: hybrid_mesh_audit <input.json>")?;
    if env::args().nth(2).is_some() { return Err("expected one input path".into()); }
    const MAX: u64 = 256 * 1024 * 1024;
    let size = fs::metadata(&path).map_err(|e| format!("metadata {path}: {e}"))?.len();
    if size > MAX { return Err(format!("input exceeds {MAX} bytes")); }
    let bytes = fs::read(&path).map_err(|e| format!("read {path}: {e}"))?;
    if bytes.len() as u64 > MAX { return Err("input exceeds size limit".into()); }
    let input: Input = serde_json::from_slice(&bytes).map_err(|e| format!("invalid input: {e}"))?;
    if input.vertices.len() > 1_000_000 || input.faces.len() > 500_000 { return Err("vertex/face limit exceeded".into()); }
    if input.vertices.iter().flatten().any(|v| !v.is_finite()) { return Err("non-finite vertex coordinate".into()); }
    if input.coordinate_space!="world" || !input.unit_scale_length.is_finite() || input.unit_scale_length<=0.0 {return Err("invalid coordinate metadata".into());}
    if input.stage!="source" && input.stage!="evaluated" {return Err("invalid stage".into());}
    let n=input.vertices.len();
    let mut corners=0usize;
    for (i, face) in input.faces.iter().enumerate() {
        corners=corners.checked_add(face.vertices.len()).ok_or("corner count overflow")?;
        if corners>4_000_000 {return Err("corner limit exceeded".into());}
        if face.vertices.len()<3 {return Err(format!("face {i} has fewer than 3 corners"));}
        if face.vertices.iter().any(|&v|v as usize>=n) {return Err(format!("face {i} index out of range"));}
    }
    if input.edges.len()>2_000_000 {return Err("edge budget exceeded".into());}
    let (uid, snapshot, stage, closed) = (input.object_uid, input.snapshot_id.clone(), input.stage.clone(), input.expect_closed);
    let mut mesh = Mesh::new(&input.name, input.vertices, input.faces);
    mesh.edges = input.edges; mesh.material_slots = input.material_slots; mesh.uv_layers = input.uv_layers;
    let diagnostic = diagnostics::diagnose(&mesh, 0, 64);
    let issues = diagnostics_topology::topology_issues(&mesh, 0, 64, closed)?;
    let uv=diagnostics_uv::validate_uvs(&mesh,0,64);
    let quality=aether_geometry::diagnostics_shape_quality::measure_face_quality(&mesh,0,64,1e-12,1e-9);
    let graph = if diagnostic.total==0 {Some(TopologyGraph::from_mesh(&mesh).summary())} else {None};
    let bounds = if mesh.vertices.is_empty() { Value::Null } else {
        let mut min = [f64::INFINITY; 3]; let mut max = [f64::NEG_INFINITY; 3];
        for v in &mesh.vertices { for axis in 0..3 { min[axis] = min[axis].min(v[axis]); max[axis] = max[axis].max(v[axis]); } }
        json!({"min": min, "max": max})
    };
    let output = json!({"object_uid": uid, "snapshot_id": snapshot, "stage": stage,
        "vertex_count": mesh.vertices.len(), "face_count": mesh.faces.len(), "bounds": bounds,
        "coordinate_space":"world","unit_scale_length":input.unit_scale_length,"backend":"blender_official+rust_native_audit","diagnostic": diagnostic, "uv":uv, "shape_quality":quality, "topology": {"issues": issues, "graph": graph, "expect_closed": closed}});
    println!("{}", serde_json::to_string(&output).map_err(|e| e.to_string())?);
    Ok(())
}
