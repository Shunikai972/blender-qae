//! Pure-Rust Wavefront OBJ + MTL reader/writer supporting:
//! - Extended vertex colors `v x y z r g b` (Blender 5.2.2 LTS `export_colors`)
//! - UV layers (`vt u v`), vertex normals (`vn x y z`), smooth flags (`s 1` / `s off`)
//! - Multi-material slots (`mtllib`, `usemtl`, `Face.material_index`)
//! - Negative and missing indices in `f v/vt/vn`
//! - Full PBR MTL properties (`Kd`, `Ks`, `Ka`, `Ke`, `Ns`, `Ni`, `d`, `Tr`, `illum`,
//!   `Pm`, `Pr`, `Ps`, `Pcr`, `map_*`, `norm`)
//!
//! Ported to match `upstream/blender/source/blender/io/wavefront_obj/`.

use aether_core::AetherError;
use aether_geometry::{Face, Mesh, UvLayer};
use std::collections::BTreeMap;
use std::fmt::Write as _;

const DEFAULT_VCOL_NAME: &str = "Col";

/// Exact IEC 61966-2-1 `linearrgb_to_srgb` matching Blender `BLI_math_color.h`.
fn linear_to_srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        if c < 0.0 { 0.0 } else { c * 12.92 }
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// Exact IEC 61966-2-1 `srgb_to_linearrgb` matching Blender `BLI_math_color.h`.
fn srgb_to_linear(c: f32) -> f32 {
    if c <= 0.040_45 {
        if c < 0.0 { 0.0 } else { c / 12.92 }
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ObjMaterial {
    pub name: String,
    pub ka: [f32; 3],
    pub kd: [f32; 3],
    pub ks: [f32; 3],
    pub ke: [f32; 3],
    pub ns: f32,
    pub ni: f32,
    pub d: f32,
    pub illum: u32,
    pub metallic: Option<f32>,
    pub roughness: Option<f32>,
    pub sheen: Option<f32>,
    pub clearcoat: Option<f32>,
    pub maps: BTreeMap<String, String>,
}

impl Default for ObjMaterial {
    fn default() -> Self {
        Self {
            name: "Material".into(),
            ka: [1.0, 1.0, 1.0],
            kd: [0.8, 0.8, 0.8],
            ks: [0.5, 0.5, 0.5],
            ke: [0.0, 0.0, 0.0],
            ns: 250.0,
            ni: 1.5,
            d: 1.0,
            illum: 2,
            metallic: None,
            roughness: None,
            sheen: None,
            clearcoat: None,
            maps: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub struct ObjScene {
    pub mesh: Mesh,
    pub materials: Vec<ObjMaterial>,
    pub mtl_libs: Vec<String>,
}

pub fn format_mtl(materials: &[ObjMaterial]) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "# Exported by AETHER aether_io::obj_mtl");
    for m in materials {
        let _ = writeln!(s, "\nnewmtl {}", m.name.replace(' ', "_"));
        let _ = writeln!(s, "Ns {}", m.ns);
        let _ = writeln!(s, "Ka {} {} {}", m.ka[0], m.ka[1], m.ka[2]);
        let _ = writeln!(s, "Kd {} {} {}", m.kd[0], m.kd[1], m.kd[2]);
        let _ = writeln!(s, "Ks {} {} {}", m.ks[0], m.ks[1], m.ks[2]);
        let _ = writeln!(s, "Ke {} {} {}", m.ke[0], m.ke[1], m.ke[2]);
        let _ = writeln!(s, "Ni {}", m.ni);
        let _ = writeln!(s, "d {}", m.d);
        let _ = writeln!(s, "illum {}", m.illum);
        if let Some(v) = m.metallic {
            let _ = writeln!(s, "Pm {v}");
        }
        if let Some(v) = m.roughness {
            let _ = writeln!(s, "Pr {v}");
        }
        if let Some(v) = m.sheen {
            let _ = writeln!(s, "Ps {v}");
        }
        if let Some(v) = m.clearcoat {
            let _ = writeln!(s, "Pcr {v}");
        }
        for (k, v) in &m.maps {
            let _ = writeln!(s, "{k} {v}");
        }
    }
    s
}

pub fn parse_mtl(text: &str) -> Result<Vec<ObjMaterial>, AetherError> {
    let mut mats: Vec<ObjMaterial> = Vec::new();
    let mut cur: Option<ObjMaterial> = None;

    let parse3 = |it: &mut std::str::SplitWhitespace<'_>| -> Result<[f32; 3], AetherError> {
        let a = it.next().ok_or_else(|| AetherError::ParseError("MTL missing float".into()))?;
        let x: f32 = a.parse().map_err(|_| AetherError::ParseError("MTL bad float".into()))?;
        let y: f32 = it.next().map(|t| t.parse().unwrap_or(x)).unwrap_or(x);
        let z: f32 = it.next().map(|t| t.parse().unwrap_or(x)).unwrap_or(x);
        if !(x.is_finite() && y.is_finite() && z.is_finite()) {
            return Err(AetherError::ParseError("MTL non-finite float".into()));
        }
        Ok([x, y, z])
    };
    let parse1 = |it: &mut std::str::SplitWhitespace<'_>| -> Result<f32, AetherError> {
        let a = it.next().ok_or_else(|| AetherError::ParseError("MTL missing scalar".into()))?;
        let v: f32 = a.parse().map_err(|_| AetherError::ParseError("MTL bad scalar".into()))?;
        if !v.is_finite() {
            return Err(AetherError::ParseError("MTL non-finite scalar".into()));
        }
        Ok(v)
    };

    for line in text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let mut parts = t.split_whitespace();
        let Some(key) = parts.next() else {
            continue;
        };
        if key == "newmtl" {
            if let Some(m) = cur.take() {
                mats.push(m);
            }
            let name = t[key.len()..].trim();
            if name.is_empty() {
                return Err(AetherError::ParseError("MTL newmtl without name".into()));
            }
            cur = Some(ObjMaterial {
                name: name.to_string(),
                ..ObjMaterial::default()
            });
            continue;
        }
        let Some(m) = cur.as_mut() else {
            continue;
        };
        match key {
            "Ka" => m.ka = parse3(&mut parts)?,
            "Kd" => m.kd = parse3(&mut parts)?,
            "Ks" => m.ks = parse3(&mut parts)?,
            "Ke" => m.ke = parse3(&mut parts)?,
            "Ns" => m.ns = parse1(&mut parts)?,
            "Ni" => m.ni = parse1(&mut parts)?,
            "d" => m.d = parse1(&mut parts)?.clamp(0.0, 1.0),
            "Tr" => m.d = (1.0 - parse1(&mut parts)?).clamp(0.0, 1.0),
            "illum" => {
                if let Some(tok) = parts.next() {
                    m.illum = tok.parse().unwrap_or(m.illum);
                }
            }
            "Pm" => m.metallic = Some(parse1(&mut parts)?),
            "Pr" => m.roughness = Some(parse1(&mut parts)?),
            "Ps" => m.sheen = Some(parse1(&mut parts)?),
            "Pcr" => m.clearcoat = Some(parse1(&mut parts)?),
            k if k.starts_with("map_") || k == "norm" || k == "bump" => {
                let val = t[k.len()..].trim().to_string();
                if !val.is_empty() {
                    m.maps.insert(k.to_string(), val);
                }
            }
            _ => {}
        }
    }
    if let Some(m) = cur {
        mats.push(m);
    }
    Ok(mats)
}

pub fn export_obj_mtl(
    mesh: &Mesh,
    materials: &[ObjMaterial],
    mtl_filename: Option<&str>,
) -> (String, String) {
    let mut obj = String::new();
    let _ = writeln!(obj, "# Exported by AETHER aether_io::obj_mtl");
    if let Some(fname) = mtl_filename {
        let _ = writeln!(obj, "mtllib {fname}");
    }
    let _ = writeln!(obj, "o {}", mesh.name.replace(' ', "_"));

    let vcol = mesh
        .vertex_colors
        .values()
        .find(|c| c.len() == mesh.vertices.len());
    for (i, v) in mesh.vertices.iter().enumerate() {
        if let Some(colors) = vcol {
            let c = colors[i];
            let _ = writeln!(
                obj,
                "v {} {} {} {} {} {}",
                v[0],
                v[1],
                v[2],
                linear_to_srgb(c[0]),
                linear_to_srgb(c[1]),
                linear_to_srgb(c[2])
            );
        } else {
            let _ = writeln!(obj, "v {} {} {}", v[0], v[1], v[2]);
        }
    }

    let uv_layer = mesh.uv_layers.first().filter(|l| l.face_corner_uvs.len() == mesh.faces.len());
    let mut uv_map: BTreeMap<[u32; 2], u32> = BTreeMap::new();
    let mut uv_coords: Vec<[f32; 2]> = Vec::new();
    let mut face_uv_ids: Vec<Vec<u32>> = Vec::with_capacity(mesh.faces.len());
    if let Some(layer) = uv_layer {
        for (fi, f) in mesh.faces.iter().enumerate() {
            let row = &layer.face_corner_uvs[fi];
            if row.len() != f.vertices.len() {
                face_uv_ids.push(Vec::new());
                continue;
            }
            let mut ids = Vec::with_capacity(row.len());
            for &uv in row {
                let key = [uv[0].to_bits(), uv[1].to_bits()];
                let id = *uv_map.entry(key).or_insert_with(|| {
                    uv_coords.push(uv);
                    uv_coords.len() as u32
                });
                ids.push(id);
            }
            face_uv_ids.push(ids);
        }
        for uv in &uv_coords {
            let _ = writeln!(obj, "vt {} {}", uv[0], uv[1]);
        }
    }

    let has_vnorm = mesh.vertex_normals.len() == mesh.vertices.len()
        && mesh.faces.iter().all(|f| f.smooth);
    if has_vnorm {
        for n in &mesh.vertex_normals {
            let _ = writeln!(obj, "vn {} {} {}", n[0], n[1], n[2]);
        }
    }

    let mut cur_mat: Option<u32> = None;
    let mut cur_smooth: Option<bool> = None;
    for (fi, f) in mesh.faces.iter().enumerate() {
        if f.vertices.len() < 3 {
            continue;
        }
        if cur_mat != Some(f.material_index) {
            let mat_name = mesh
                .material_slots
                .get(f.material_index as usize)
                .map(String::as_str)
                .or_else(|| materials.get(f.material_index as usize).map(|m| m.name.as_str()));
            if let Some(nm) = mat_name {
                let _ = writeln!(obj, "usemtl {}", nm.replace(' ', "_"));
            }
            cur_mat = Some(f.material_index);
        }
        if cur_smooth != Some(f.smooth) {
            let _ = writeln!(obj, "s {}", if f.smooth { "1" } else { "0" });
            cur_smooth = Some(f.smooth);
        }
        let _ = write!(obj, "f");
        let uv_ids = face_uv_ids.get(fi).filter(|r| r.len() == f.vertices.len());
        for (ci, &vi) in f.vertices.iter().enumerate() {
            let v1 = vi + 1;
            match (uv_ids.map(|r| r[ci]), has_vnorm) {
                (Some(t1), true) => {
                    let _ = write!(obj, " {v1}/{t1}/{v1}");
                }
                (Some(t1), false) => {
                    let _ = write!(obj, " {v1}/{t1}");
                }
                (None, true) => {
                    let _ = write!(obj, " {v1}//{v1}");
                }
                (None, false) => {
                    let _ = write!(obj, " {v1}");
                }
            }
        }
        obj.push('\n');
    }

    (obj, format_mtl(materials))
}

fn resolve_obj_index(raw: i64, len: usize) -> Option<usize> {
    if raw > 0 {
        let idx = (raw - 1) as usize;
        (idx < len).then_some(idx)
    } else if raw < 0 {
        let idx = len.checked_add_signed(raw as isize)?;
        (idx < len).then_some(idx)
    } else {
        None
    }
}

pub fn import_obj_mtl(
    obj_text: &str,
    mtl_text: Option<&str>,
    default_name: &str,
) -> Result<ObjScene, AetherError> {
    let materials = match mtl_text {
        Some(t) => parse_mtl(t)?,
        None => Vec::new(),
    };
    let mut name = default_name.to_string();
    let mut vertices: Vec<[f64; 3]> = Vec::new();
    let mut colors: Vec<Option<[f32; 4]>> = Vec::new();
    let mut uvs: Vec<[f32; 2]> = Vec::new();
    let mut normals: Vec<[f64; 3]> = Vec::new();
    let mut faces: Vec<Face> = Vec::new();
    let mut face_corner_uvs: Vec<Vec<[f32; 2]>> = Vec::new();
    let mut any_uv = false;
    let mut any_color = false;
    let mut slot_names: Vec<String> = Vec::new();
    let mut slot_map: BTreeMap<String, u32> = BTreeMap::new();
    let mut mtl_libs: Vec<String> = Vec::new();
    let mut active_mat: u32 = 0;
    let mut active_smooth = false;
    let mut vert_normal_acc: Vec<[f64; 3]> = Vec::new();

    for line in obj_text.lines() {
        let t = line.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        let mut parts = t.split_whitespace();
        match parts.next() {
            Some("mtllib") => {
                let lib = t["mtllib".len()..].trim();
                if !lib.is_empty() {
                    mtl_libs.push(lib.to_string());
                }
            }
            Some("o") => {
                if let Some(n) = parts.next() {
                    name = n.to_string();
                }
            }
            Some("v") => {
                let vals: Vec<f64> = parts
                    .filter_map(|p| p.parse::<f64>().ok())
                    .collect();
                if vals.len() < 3 || !vals[0].is_finite() || !vals[1].is_finite() || !vals[2].is_finite() {
                    return Err(AetherError::ParseError("OBJ invalid vertex".into()));
                }
                vertices.push([vals[0], vals[1], vals[2]]);
                vert_normal_acc.push([0.0; 3]);
                if vals.len() >= 6 {
                    any_color = true;
                    let a = vals.get(6).copied().unwrap_or(1.0) as f32;
                    colors.push(Some([
                        srgb_to_linear(vals[3] as f32),
                        srgb_to_linear(vals[4] as f32),
                        srgb_to_linear(vals[5] as f32),
                        a,
                    ]));
                } else {
                    colors.push(None);
                }
            }
            Some("vt") => {
                let u: f32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let v: f32 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                uvs.push([u, v]);
            }
            Some("vn") => {
                let nx: f64 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let ny: f64 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                let nz: f64 = parts.next().and_then(|s| s.parse().ok()).unwrap_or(0.0);
                normals.push([nx, ny, nz]);
            }
            Some("usemtl") => {
                let mname = t["usemtl".len()..].trim();
                if !mname.is_empty() {
                    active_mat = *slot_map.entry(mname.to_string()).or_insert_with(|| {
                        let id = slot_names.len() as u32;
                        slot_names.push(mname.to_string());
                        id
                    });
                }
            }
            Some("s") => {
                active_smooth = match parts.next() {
                    Some("0") | Some("off") | Some("OFF") => false,
                    Some(_) => true,
                    None => false,
                };
            }
            Some("f") => {
                let mut fverts = Vec::new();
                let mut fuvs = Vec::new();
                for tok in parts {
                    let segs: Vec<&str> = tok.split('/').collect();
                    let Some(v_raw) = segs.first().and_then(|s| s.parse::<i64>().ok()) else {
                        continue;
                    };
                    let Some(vi) = resolve_obj_index(v_raw, vertices.len()) else {
                        continue;
                    };
                    fverts.push(vi as u32);
                    if let Some(vt_s) = segs.get(1).filter(|s| !s.is_empty()) {
                        if let Ok(vt_raw) = vt_s.parse::<i64>() {
                            if let Some(ti) = resolve_obj_index(vt_raw, uvs.len()) {
                                fuvs.push(uvs[ti]);
                                any_uv = true;
                            } else {
                                fuvs.push([0.0, 0.0]);
                            }
                        }
                    } else {
                        fuvs.push([0.0, 0.0]);
                    }
                    if let Some(vn_s) = segs.get(2).filter(|s| !s.is_empty()) {
                        if let Ok(vn_raw) = vn_s.parse::<i64>() {
                            if let Some(ni) = resolve_obj_index(vn_raw, normals.len()) {
                                vert_normal_acc[vi][0] += normals[ni][0];
                                vert_normal_acc[vi][1] += normals[ni][1];
                                vert_normal_acc[vi][2] += normals[ni][2];
                            }
                        }
                    }
                }
                if fverts.len() >= 3 {
                    faces.push(Face {
                        vertices: fverts,
                        material_index: active_mat,
                        smooth: active_smooth,
                    });
                    face_corner_uvs.push(fuvs);
                }
            }
            _ => {}
        }
    }

    if vertices.is_empty() {
        return Err(AetherError::ParseError("OBJ contains no vertices".into()));
    }
    let mut mesh = Mesh::new(name, vertices, faces);
    mesh.material_slots = slot_names;
    if any_uv {
        mesh.uv_layers = vec![UvLayer {
            name: "UVMap".into(),
            face_corner_uvs,
        }];
    }
    if any_color {
        let resolved: Vec<[f32; 4]> = colors
            .into_iter()
            .map(|c| c.unwrap_or([1.0, 1.0, 1.0, 1.0]))
            .collect();
        mesh.vertex_colors.insert(DEFAULT_VCOL_NAME.into(), resolved);
    }
    let has_acc_normals = vert_normal_acc
        .iter()
        .any(|n| n[0] * n[0] + n[1] * n[1] + n[2] * n[2] > 1e-18);
    if has_acc_normals {
        mesh.vertex_normals = vert_normal_acc
            .into_iter()
            .map(|n| {
                let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                if len > 1e-12 {
                    [n[0] / len, n[1] / len, n[2] / len]
                } else {
                    [0.0, 0.0, 1.0]
                }
            })
            .collect();
    }
    Ok(ObjScene {
        mesh,
        materials,
        mtl_libs,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn obj_mtl_roundtrip_preserves_colors_uvs_materials_and_smooth() {
        let mut m = Mesh::create_box("Multi", [1.0, 2.0, 3.0]);
        m.material_slots = vec!["Red".into(), "Blue".into()];
        for (i, f) in m.faces.iter_mut().enumerate() {
            f.material_index = (i % 2) as u32;
            f.smooth = i % 2 == 1;
        }
        m.uv_layers = vec![UvLayer {
            name: "UVMap".into(),
            face_corner_uvs: m
                .faces
                .iter()
                .map(|f| {
                    f.vertices
                        .iter()
                        .enumerate()
                        .map(|(k, _)| [k as f32 * 0.25, if k >= 2 { 1.0 } else { 0.0 }])
                        .collect()
                })
                .collect(),
        }];
        m.vertex_colors.insert(
            "Col".into(),
            (0..m.vertices.len())
                .map(|i| [i as f32 / 7.0, 0.25, 0.75, 1.0])
                .collect(),
        );
        let mats = vec![
            ObjMaterial {
                name: "Red".into(),
                kd: [0.8, 0.1, 0.1],
                metallic: Some(0.2),
                roughness: Some(0.4),
                ..ObjMaterial::default()
            },
            ObjMaterial {
                name: "Blue".into(),
                kd: [0.1, 0.2, 0.9],
                d: 0.75,
                maps: BTreeMap::from([("map_Kd".into(), "blue.png".into())]),
                ..ObjMaterial::default()
            },
        ];
        let (obj, mtl) = export_obj_mtl(&m, &mats, Some("multi.mtl"));
        let imported = import_obj_mtl(&obj, Some(&mtl), "Multi").unwrap();
        assert_eq!(imported.mtl_libs, vec!["multi.mtl"]);
        assert_eq!(imported.mesh.material_slots, vec!["Red", "Blue"]);
        assert_eq!(imported.materials.len(), 2);
        assert_eq!(imported.materials[0].metallic, Some(0.2));
        assert_eq!(imported.materials[1].d, 0.75);
        assert_eq!(imported.materials[1].maps.get("map_Kd").map(String::as_str), Some("blue.png"));
        assert_eq!(imported.mesh.faces[0].material_index, 0);
        assert_eq!(imported.mesh.faces[1].material_index, 1);
        assert!(!imported.mesh.faces[0].smooth && imported.mesh.faces[1].smooth);
        assert_eq!(imported.mesh.uv_layers.len(), 1);
        assert_eq!(imported.mesh.uv_layers[0].face_corner_uvs[0][1], [0.25, 0.0]);
        let col = imported.mesh.vertex_colors.get("Col").unwrap();
        assert!((col[3][0] - 3.0 / 7.0).abs() < 1e-6);
    }
}
