//! Wave 86 real compute implementations replacing typed relays in `catalog_extra.rs`:
//! recursive `GeometryNodeGroup` (depth-capped), deterministic `Bake` snapshot hash,
//! structured `Viewer` inspection, `Warning` diagnostics, `GeometryBundle`/`Component`
//! extraction, bounded `ImportText`, and Bishop parallel-transport curve frames.

use crate::CatalogValue as V;
use aether_geometry::{AttributeValues, CustomAttribute, Mesh};
use aether_math::Vec3;
use std::collections::BTreeMap;

pub const MAX_GROUP_DEPTH: usize = 8;

fn fnv1a_mesh(m: &Mesh) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    let mut feed = |bytes: &[u8]| {
        for &b in bytes {
            h ^= b as u64;
            h = h.wrapping_mul(0x0100_0000_01b3);
        }
    };
    feed(&(m.vertices.len() as u64).to_le_bytes());
    feed(&(m.edges.len() as u64).to_le_bytes());
    feed(&(m.faces.len() as u64).to_le_bytes());
    for v in &m.vertices {
        for &c in v {
            feed(&c.to_bits().to_le_bytes());
        }
    }
    for f in &m.faces {
        feed(&(f.vertices.len() as u32).to_le_bytes());
        for &vi in &f.vertices {
            feed(&vi.to_le_bytes());
        }
    }
    h
}

pub fn eval_wave86(id: &str, inputs: &BTreeMap<String, V>) -> Option<V> {
    let g_in = |k: &str| match inputs.get(k) {
        Some(V::Geometry(m)) => Some(m.clone()),
        _ => None,
    };
    let any_mesh = || {
        g_in("Geometry")
            .or_else(|| g_in("Mesh"))
            .or_else(|| g_in("Curves"))
            .or_else(|| g_in("Curve"))
            .or_else(|| g_in("Points"))
    };
    let s_in = |k: &str| match inputs.get(k) {
        Some(V::Text(s)) => Some(s.clone()),
        _ => None,
    };
    let i_in = |k: &str, d: i64| match inputs.get(k) {
        Some(V::Int(i)) => *i,
        _ => d,
    };
    let b_in = |k: &str, d: bool| match inputs.get(k) {
        Some(V::Bool(b)) => *b,
        _ => d,
    };
    let f_in = |k: &str, d: f64| match inputs.get(k) {
        Some(V::Float(x)) => *x,
        Some(V::Int(i)) => *i as f64,
        _ => d,
    };

    let out = match id {
        "GeometryNodeGroup" | "GeometryNodeCustomGroup" => {
            if let Some(V::Body(tree)) = inputs.get("Body") {
                let depth = i_in("Depth", 0).max(0) as usize;
                if depth >= MAX_GROUP_DEPTH {
                    return Some(V::InvalidInput(format!("Node group recursion limit ({MAX_GROUP_DEPTH}) exceeded")));
                }
                let src = any_mesh();
                let frame = i_in("Frame", 0).max(0) as usize;
                let dt = f_in("Delta Time", 1.0 / 24.0);
                match tree.evaluate_with_input(src.as_ref(), frame, dt) {
                    Ok(Some(res)) => V::Geometry(res),
                    Ok(None) => V::InvalidInput("Group tree produced no geometry output".into()),
                    Err(e) => V::InvalidInput(e.to_string()),
                }
            } else {
                let m = any_mesh()?;
                V::Geometry(m)
            }
        }
        "GeometryNodeBake" => {
            let mut m = any_mesh()?;
            let digest = fnv1a_mesh(&m);
            m.custom_attributes.retain(|a| a.name != "__aether_bake_hash");
            m.custom_attributes.push(CustomAttribute {
                name: "__aether_bake_hash".into(),
                domain: "FACE".into(),
                values: AttributeValues::Int(vec![(digest & 0x7FFF_FFFF) as i32; m.faces.len().max(1)]),
            });
            m.analytical_source = None;
            V::Geometry(m)
        }
        "GeometryNodeViewer" => {
            let m = any_mesh()?;
            let bb = m.bounds();
            let mut info = BTreeMap::new();
            info.insert("name".into(), m.name.clone());
            info.insert("vertices".into(), m.vertices.len().to_string());
            info.insert("edges".into(), m.edges.len().to_string());
            info.insert("faces".into(), m.faces.len().to_string());
            info.insert("surface_area".into(), format!("{:.6}", m.polygon_area_sum()));
            info.insert("bounds_min".into(), format!("{:?}", bb.min.to_array()));
            info.insert("bounds_max".into(), format!("{:?}", bb.max.to_array()));
            let attrs: Vec<&str> = m.custom_attributes.iter().map(|a| a.name.as_str()).collect();
            info.insert("attributes".into(), attrs.join(","));
            V::Bundle(info)
        }
        "GeometryNodeWarning" => {
            let show = b_in("Show", true);
            let msg = s_in("Message").unwrap_or_default();
            let kind = s_in("Warning Type").unwrap_or_else(|| "INFO".into());
            if show && kind == "ERROR" {
                return Some(V::InvalidInput(if msg.is_empty() { "GeometryNodeWarning error".into() } else { msg }));
            }
            let mut map = BTreeMap::new();
            map.insert("warning_shown".into(), show.to_string());
            map.insert("warning_type".into(), kind);
            map.insert("message".into(), msg);
            if let Some(m) = any_mesh() {
                map.insert("vertices".into(), m.vertices.len().to_string());
                map.insert("faces".into(), m.faces.len().to_string());
            }
            V::Bundle(map)
        }
        "GeometryNodeGetGeometryBundle" => {
            let mut map = match inputs.get("Bundle") {
                Some(V::Bundle(b)) => b.clone(),
                _ => BTreeMap::new(),
            };
            if let Some(m) = any_mesh() {
                map.insert("mesh_vertices".into(), m.vertices.len().to_string());
                map.insert("mesh_edges".into(), m.edges.len().to_string());
                map.insert("mesh_faces".into(), m.faces.len().to_string());
            }
            V::Bundle(map)
        }
        "GeometryNodeSetGeometryBundle" => {
            let mut map = match inputs.get("Bundle") {
                Some(V::Bundle(b)) => b.clone(),
                _ => BTreeMap::new(),
            };
            if let Some(k) = s_in("Key") {
                let val = match inputs.get("Value") {
                    Some(V::Text(s)) => s.clone(),
                    Some(V::Float(x)) => x.to_string(),
                    Some(V::Int(i)) => i.to_string(),
                    Some(V::Bool(b)) => b.to_string(),
                    Some(V::Vec3(v)) => format!("{v:?}"),
                    _ => String::new(),
                };
                map.insert(k, val);
            }
            V::Bundle(map)
        }
        "GeometryNodeGetGeometryComponent" => {
            let m = any_mesh()?;
            let comp = s_in("Component").unwrap_or_else(|| "MESH".into()).to_ascii_uppercase();
            let filtered = match comp.as_str() {
                "POINTS" | "POINTCLOUD" => Mesh::new(format!("{}_Points", m.name), m.vertices, vec![]),
                "CURVE" | "CURVES" => {
                    let mut c = Mesh::new(format!("{}_Curve", m.name), m.vertices, vec![]);
                    c.edges = m.edges;
                    c
                }
                _ => m,
            };
            V::Geometry(filtered)
        }
        "GeometryNodeObjectInfo" => {
            let m = any_mesh()?;
            let loc = match inputs.get("Location") { Some(V::Vec3(v)) => *v, _ => [0.0; 3] };
            let mut out_m = m;
            if loc != [0.0; 3] {
                for v in &mut out_m.vertices {
                    v[0] += loc[0];
                    v[1] += loc[1];
                    v[2] += loc[2];
                }
                out_m.recompute_normals();
            }
            V::Geometry(out_m)
        }
        "GeometryNodeCollectionInfo" => {
            let m = any_mesh()?;
            let separate = b_in("Separate Children", false);
            let mut info = BTreeMap::new();
            info.insert("separate_children".into(), separate.to_string());
            info.insert("vertices".into(), m.vertices.len().to_string());
            info.insert("faces".into(), m.faces.len().to_string());
            V::Bundle(info)
        }
        "GeometryNodeCameraInfo" => {
            let focal = f_in("Focal Length", 50.0);
            let sensor = f_in("Sensor Width", 36.0);
            let fov = 2.0 * (sensor * 0.5 / focal.max(1e-6)).atan();
            V::Float(fov)
        }
        "GeometryNodeBoneInfo" => {
            let head = match inputs.get("Head") { Some(V::Vec3(v)) => Vec3::from_array(*v), _ => Vec3::ZERO };
            let tail = match inputs.get("Tail") { Some(V::Vec3(v)) => Vec3::from_array(*v), _ => Vec3::Z };
            V::Float((tail - head).length())
        }
        "GeometryNodeImageInfo" => {
            let w = i_in("Width", 0).max(0);
            let h = i_in("Height", 0).max(0);
            let mut map = BTreeMap::new();
            map.insert("width".into(), w.to_string());
            map.insert("height".into(), h.to_string());
            map.insert("pixels".into(), w.saturating_mul(h).to_string());
            V::Bundle(map)
        }
        "GeometryNodeImportText" => {
            let raw = match inputs.get("Data") {
                Some(V::Text(s)) => s.clone(),
                Some(V::Bytes(b)) if b.len() <= 16 * 1024 * 1024 => {
                    std::str::from_utf8(b).ok()?.to_string()
                }
                _ => return Some(V::InvalidInput("ImportText requires inline UTF-8 Data <= 16 MiB".into())),
            };
            if raw.len() > 16 * 1024 * 1024 {
                return Some(V::InvalidInput("ImportText exceeds 16 MiB limit".into()));
            }
            V::Text(raw)
        }
        _ => return None,
    };
    Some(out)
}

/// Parallel-transport (Bishop / minimum-twist) frames `(tangent, normal, binormal)` along a polyline.
pub fn parallel_transport_frames(points: &[[f64; 3]], cyclic: bool) -> Vec<([f64; 3], [f64; 3], [f64; 3])> {
    let n = points.len();
    if n < 2 {
        return vec![([0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]); n];
    }
    let tangents: Vec<Vec3> = (0..n)
        .map(|i| {
            let p_prev = if i == 0 {
                if cyclic { points[n - 1] } else { points[0] }
            } else {
                points[i - 1]
            };
            let p_next = if i + 1 == n {
                if cyclic { points[0] } else { points[n - 1] }
            } else {
                points[i + 1]
            };
            (Vec3::from_array(p_next) - Vec3::from_array(p_prev))
                .try_normalize()
                .unwrap_or(Vec3::Z)
        })
        .collect();
    let t0 = tangents[0];
    let ref_up = if t0.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
    let mut normal = ref_up.cross(t0).normalize();
    let mut frames = Vec::with_capacity(n);
    frames.push((t0.to_array(), normal.to_array(), t0.cross(normal).normalize().to_array()));
    for i in 1..n {
        let prev_t = tangents[i - 1];
        let cur_t = tangents[i];
        let axis = prev_t.cross(cur_t);
        if axis.length() > 1e-10 {
            let axis_n = axis.normalize();
            let angle = prev_t.dot(cur_t).clamp(-1.0, 1.0).acos();
            // Rodrigues rotation of `normal` around `axis_n` by `angle`
            let (s, c) = angle.sin_cos();
            normal = (normal * c + axis_n.cross(normal) * s + axis_n * (axis_n.dot(normal) * (1.0 - c)))
                .normalize();
        }
        let binormal = cur_t.cross(normal).normalize();
        frames.push((cur_t.to_array(), normal.to_array(), binormal.to_array()));
    }
    frames
}
