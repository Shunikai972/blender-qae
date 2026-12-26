//! Real typed evaluation for the 20 external-reference and UI/tool/gizmo Geometry Nodes.
//! Every node validates required caller-supplied context inputs explicitly and never silently
//! forwards unrelated values or fabricates host filesystem/GUI state.

use crate::catalog::CatalogValue as V;
use aether_geometry::{AttributeValues, CustomAttribute};
use std::collections::BTreeMap;

fn get_f(inputs: &BTreeMap<String, V>, key: &str, default: f64) -> f64 {
    match inputs.get(key) {
        Some(V::Float(x)) if x.is_finite() => *x,
        Some(V::Int(n)) => *n as f64,
        _ => default,
    }
}

fn get_i(inputs: &BTreeMap<String, V>, key: &str, default: i64) -> i64 {
    match inputs.get(key) {
        Some(V::Int(n)) => *n,
        Some(V::Float(x)) if x.is_finite() => *x as i64,
        _ => default,
    }
}

fn get_b(inputs: &BTreeMap<String, V>, key: &str, default: bool) -> bool {
    match inputs.get(key) {
        Some(V::Bool(b)) => *b,
        _ => default,
    }
}

fn get_v3(inputs: &BTreeMap<String, V>, key: &str) -> Option<[f64; 3]> {
    match inputs.get(key) {
        Some(V::Vec3(v)) if v.iter().all(|c| c.is_finite()) => Some(*v),
        _ => None,
    }
}

fn get_str<'a>(inputs: &'a BTreeMap<String, V>, key: &str) -> Option<&'a str> {
    match inputs.get(key) {
        Some(V::Text(s)) if !s.is_empty() => Some(s.as_str()),
        _ => None,
    }
}

/// Evaluate one of the 10 external-reference or 10 context/gizmo/tool Geometry Nodes.
pub fn eval_context_node(bl_idname: &str, inputs: &BTreeMap<String, V>) -> Option<V> {
    let err = |msg: &str| Some(V::InvalidInput(format!("{bl_idname}: {msg}")));
    match bl_idname {
        // --- 10 external-reference nodes ---
        "GeometryNodeSelfObject" => {
            if let Some(V::Geometry(m)) = inputs.get("Geometry").or_else(|| inputs.get("Object")) {
                return Some(V::Geometry(m.clone()));
            }
            match get_str(inputs, "Name").or_else(|| get_str(inputs, "Object")) {
                Some(nm) => Some(V::Text(nm.to_owned())),
                None => err("missing SelfObject context (Name or Geometry)"),
            }
        }
        "GeometryNodeInputObject" => {
            if let Some(V::Geometry(m)) = inputs.get("Object") {
                return Some(V::Geometry(m.clone()));
            }
            match get_str(inputs, "Object").or_else(|| get_str(inputs, "Name")) {
                Some(nm) => Some(V::Text(nm.to_owned())),
                None => err("missing Object reference"),
            }
        }
        "GeometryNodeInputCollection" => match inputs.get("Collection") {
            Some(V::Geometry(m)) => Some(V::Geometry(m.clone())),
            Some(V::Text(s)) if !s.is_empty() => Some(V::Text(s.clone())),
            Some(V::Bundle(b)) => Some(V::Bundle(b.clone())),
            _ => err("missing Collection reference"),
        },
        "GeometryNodeCollectionChildren" => {
            let sep = get_b(inputs, "Separate Children", false);
            let reset = get_b(inputs, "Reset Children", false);
            if let Some(V::Text(csv)) = inputs.get("Collection") {
                let mut names: Vec<&str> = csv.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
                if sep {
                    names.sort_unstable();
                }
                let mut b = BTreeMap::new();
                for (i, nm) in names.into_iter().enumerate() {
                    b.insert(format!("child_{i}"), if reset { format!("{nm}@origin") } else { nm.to_owned() });
                }
                Some(V::Bundle(b))
            } else if let Some(V::Bundle(b)) = inputs.get("Collection") {
                Some(V::Bundle(b.clone()))
            } else {
                err("missing Collection list (comma-separated Text or Bundle)")
            }
        }
        "GeometryNodeInputMaterial" => match inputs.get("Material") {
            Some(V::Text(s)) if !s.is_empty() => Some(V::Text(format!("material:{s}"))),
            Some(V::Int(id)) if *id >= 0 => Some(V::Int(*id)),
            _ => err("missing Material name or index"),
        },
        "GeometryNodeInputFont" => match inputs.get("Font") {
            Some(V::Text(s)) if !s.is_empty() => Some(V::Text(format!("font:{s}"))),
            Some(V::Bytes(b)) if !b.is_empty() => Some(V::Int(b.len() as i64)),
            _ => err("missing Font name or font data bytes"),
        },
        "GeometryNodeInputImage" => match inputs.get("Image") {
            Some(V::Bytes(b)) if !b.is_empty() => Some(V::Bytes(b.clone())),
            Some(V::Text(s)) if !s.is_empty() => Some(V::Text(format!("image:{s}"))),
            _ => err("missing Image bytes or name"),
        },
        "GeometryNodeImageTexture" => {
            fn map_index(i: i64, dim: i64, ext: &str, closest: bool) -> Option<usize> {
                if closest && ext == "CLIP" {
                    if i < 0 || i > dim {
                        return None;
                    }
                    return Some(i.min(dim - 1) as usize);
                }
                match ext {
                    "REPEAT" => Some(i.rem_euclid(dim) as usize),
                    "EXTEND" => Some(i.clamp(0, dim - 1) as usize),
                    "CLIP" => {
                        if i < 0 || i >= dim {
                            None
                        } else {
                            Some(i as usize)
                        }
                    }
                    "MIRROR" => {
                        let period = dim * 2;
                        let m = i.rem_euclid(period);
                        let m = if m >= dim { period - m - 1 } else { m };
                        Some(m as usize)
                    }
                    _ => None,
                }
            }

            fn axis_coord(x: f32) -> Option<(i64, f32)> {
                if !x.is_finite() {
                    return None;
                }
                let xf = x as f64;
                const MARGIN: f64 = 8.0;
                if xf < i32::MIN as f64 + MARGIN || xf > i32::MAX as f64 - MARGIN {
                    return None;
                }
                let index = x.trunc() as i64 - if x < 0.0 { 1 } else { 0 };
                let frac = x - index as f32;
                if !frac.is_finite() || frac < 0.0 || frac > 1.0 {
                    return None;
                }
                Some((index, frac))
            }

            fn axis_taps(
                coord: f32,
                dim: i64,
                ext: &str,
                interpolation: &str,
            ) -> Option<([Option<usize>; 4], [f32; 4], usize)> {
                let closest = interpolation == "CLOSEST";
                let cubic = interpolation == "CUBIC" || interpolation == "SMART";
                let x = if closest {
                    coord * dim as f32
                } else {
                    coord * dim as f32 - 0.5
                };
                let (index, t) = axis_coord(x)?;
                if closest {
                    let mut taps = [None; 4];
                    taps[0] = map_index(index, dim, ext, true);
                    return Some((taps, [1.0, 0.0, 0.0, 0.0], 1));
                }
                if !cubic {
                    let mut taps = [None; 4];
                    taps[0] = map_index(index, dim, ext, false);
                    taps[1] = map_index(index + 1, dim, ext, false);
                    return Some((taps, [1.0 - t, t, 0.0, 0.0], 2));
                }
                let weights = [
                    (((-1.0 / 6.0 * t + 0.5) * t - 0.5) * t + 1.0 / 6.0),
                    ((0.5 * t - 1.0) * t) * t + 2.0 / 3.0,
                    ((-0.5 * t + 0.5) * t + 0.5) * t + 1.0 / 6.0,
                    1.0 / 6.0 * t * t * t,
                ];
                let indices = [index - 1, index, index + 1, index + 2];
                let mut taps = [None; 4];
                for k in 0..4 {
                    taps[k] = map_index(indices[k], dim, ext, false);
                }
                Some((taps, weights, 4))
            }

            let Some(V::Bytes(rgba)) = inputs.get("Image") else {
                return err("missing RGBA8 Image bytes");
            };
            let w = get_i(inputs, "Width", 0);
            let h = get_i(inputs, "Height", 0);
            if w <= 0 || h <= 0 {
                return err("Image dimensions do not match RGBA8 byte length");
            }
            if w > i32::MAX as i64 || h > i32::MAX as i64 {
                return err("Image dimensions exceed supported range");
            }
            if (w as usize).checked_mul(h as usize).and_then(|n| n.checked_mul(4)) != Some(rgba.len()) {
                return err("Image dimensions do not match RGBA8 byte length");
            }
            let interpolation = match inputs.get("Interpolation") {
                None => "LINEAR",
                Some(V::Text(s)) => s.as_str(),
                _ => return err("invalid Image Texture interpolation"),
            };
            if !matches!(interpolation, "LINEAR" | "CLOSEST" | "CUBIC" | "SMART") {
                return err("invalid Image Texture interpolation");
            }
            let ext = match inputs.get("Extension") {
                None => "REPEAT",
                Some(V::Text(s)) => s.as_str(),
                _ => return err("invalid Image Texture extension"),
            };
            if !matches!(ext, "REPEAT" | "EXTEND" | "CLIP" | "MIRROR") {
                return err("invalid Image Texture extension");
            }
            let uv = match inputs.get("Vector") {
                None => [0.0, 0.0, 0.0],
                Some(V::Vec3(uv)) if uv.iter().all(|v| v.is_finite()) => *uv,
                _ => return err("Image Texture UV must be a finite vector"),
            };
            let u = uv[0] as f32;
            let v = uv[1] as f32;
            if !u.is_finite() || !v.is_finite() {
                return err("Image Texture UV must be finite");
            }
            let zero = [0.0f32; 4];
            // Clip is applied to individual taps, not the entire UV: filters
            // retain partial contributions across the image perimeter.
            let (xs, wx, nx) = match axis_taps(u, w, ext, interpolation) {
                Some(value) => value,
                None => return err("Image Texture UV coordinate out of range"),
            };
            let (ys, wy, ny) = match axis_taps(v, h, ext, interpolation) {
                Some(value) => value,
                None => return err("Image Texture UV coordinate out of range"),
            };
            let mut out = zero;
            for yi in 0..ny {
                let Some(ty) = ys[yi] else {
                    continue;
                };
                for xi in 0..nx {
                    let Some(tx) = xs[xi] else {
                        continue;
                    };
                    let weight = wx[xi] * wy[yi];
                    let off = (ty * w as usize + tx) * 4;
                    let Some(pixel) = rgba.get(off..off + 4) else {
                        return err("Image Texture pixel index out of range");
                    };
                    for c in 0..4 {
                        out[c] += pixel[c] as f32 / 255.0 * weight;
                    }
                }
            }
            Some(V::Color(out))
        }
        "GeometryNodeInputActiveCamera" => {
            if let Some(loc) = get_v3(inputs, "Location") {
                Some(V::Vec3(loc))
            } else if let Some(nm) = get_str(inputs, "Camera") {
                Some(V::Text(format!("camera:{nm}")))
            } else {
                err("missing Camera name or Location")
            }
        }
        "GeometryNodeSampleSoundFrequencies" => {
            let Some(V::Bytes(pcm)) = inputs.get("Sound").or_else(|| inputs.get("Samples")) else {
                return err("missing PCM f32 LE Samples bytes");
            };
            if pcm.len() < 4 || pcm.len() % 4 != 0 || pcm.len() > 4 * 65_536 {
                return err("invalid PCM f32 sample buffer size");
            }
            let sr = get_f(inputs, "Sample Rate", 48_000.0).max(1.0);
            let lo = get_f(inputs, "Low Frequency", 20.0).max(0.0);
            let hi = get_f(inputs, "High Frequency", 20_000.0).max(lo);
            let samples: Vec<f64> = pcm
                .chunks_exact(4)
                .map(|c| f32::from_le_bytes(c.try_into().unwrap()) as f64)
                .collect();
            let n = samples.len();
            if n == 0 || samples.iter().any(|x| !x.is_finite()) {
                return err("non-finite audio samples");
            }
            // Real Hann-windowed DFT band magnitude mean over [lo, hi] Hz.
            let mut sum_mag = 0.0f64;
            let mut bins = 0usize;
            let max_k = n / 2;
            for k in 0..=max_k {
                let freq = k as f64 * sr / n as f64;
                if freq < lo || freq > hi {
                    continue;
                }
                let mut re = 0.0f64;
                let mut im = 0.0f64;
                for (i, &s) in samples.iter().enumerate() {
                    let win = if n > 1 {
                        0.5 * (1.0 - (std::f64::consts::TAU * i as f64 / (n - 1) as f64).cos())
                    } else {
                        1.0
                    };
                    let ang = std::f64::consts::TAU * k as f64 * i as f64 / n as f64;
                    re += s * win * ang.cos();
                    im -= s * win * ang.sin();
                }
                sum_mag += (re * re + im * im).sqrt() / n as f64;
                bins += 1;
            }
            if bins == 0 {
                return Some(V::Float(0.0));
            }
            Some(V::Float(sum_mag / bins as f64))
        }

        // --- 10 UI / viewport / gizmo / interactive-tool nodes ---
        "GeometryNodeViewportTransform" => match inputs.get("View Matrix") {
            Some(V::Matrix4(m)) if m.iter().all(|c| c.is_finite()) => Some(V::Matrix4(*m)),
            _ => {
                if let Some(loc) = get_v3(inputs, "Location") {
                    let mut m = [0.0; 16];
                    m[0] = 1.0; m[5] = 1.0; m[10] = 1.0; m[15] = 1.0;
                    m[3] = loc[0]; m[7] = loc[1]; m[11] = loc[2];
                    Some(V::Matrix4(m))
                } else {
                    err("missing View Matrix or Location context")
                }
            }
        },
        "GeometryNodeGizmoDial" => {
            if !inputs.contains_key("Value") && !inputs.contains_key("Delta") {
                return err("missing Value/Delta angle context");
            }
            Some(V::Float(get_f(inputs, "Value", 0.0) + get_f(inputs, "Delta", 0.0)))
        }
        "GeometryNodeGizmoLinear" => {
            if !inputs.contains_key("Value") && !inputs.contains_key("Delta") {
                return err("missing Value/Delta offset context");
            }
            Some(V::Float(get_f(inputs, "Value", 0.0) + get_f(inputs, "Delta", 0.0)))
        }
        "GeometryNodeGizmoTransform" => {
            let base = get_v3(inputs, "Value").or_else(|| get_v3(inputs, "Translation"));
            let delta = get_v3(inputs, "Delta").unwrap_or([0.0; 3]);
            match base {
                Some(b) => Some(V::Vec3([b[0] + delta[0], b[1] + delta[1], b[2] + delta[2]])),
                None => err("missing Value/Translation context"),
            }
        }
        "GeometryNodeTool3DCursor" => match get_v3(inputs, "Location") {
            Some(loc) => Some(V::Vec3(loc)),
            None => err("missing 3D Cursor Location context"),
        },
        "GeometryNodeToolMousePosition" => {
            if !inputs.contains_key("Mouse X") || !inputs.contains_key("Mouse Y") {
                return err("missing Mouse X/Y viewport event context");
            }
            let mx = get_f(inputs, "Mouse X", 0.0);
            let my = get_f(inputs, "Mouse Y", 0.0);
            let rw = get_f(inputs, "Region Width", 1.0).max(1.0);
            let rh = get_f(inputs, "Region Height", 1.0).max(1.0);
            if get_b(inputs, "Normalize", false) {
                Some(V::Vec3([mx / rw, my / rh, 0.0]))
            } else {
                Some(V::Vec3([mx, my, 0.0]))
            }
        }
        "GeometryNodeToolActiveElement" => {
            let Some(V::Geometry(m)) = inputs.get("Geometry") else {
                return err("missing Geometry context");
            };
            let idx = get_i(inputs, "Index", -1);
            let dom = get_str(inputs, "Domain").unwrap_or("POINT");
            let count = match dom {
                "FACE" => m.faces.len(),
                "EDGE" => m.edges.len(),
                _ => m.vertices.len(),
            };
            if idx < 0 || idx as usize >= count {
                return err("active element index out of range");
            }
            Some(V::Int(idx))
        }
        "GeometryNodeToolFaceSet" => {
            let Some(V::Geometry(m)) = inputs.get("Geometry") else {
                return err("missing Geometry context");
            };
            let idx = get_i(inputs, "Index", 0).max(0) as usize;
            let val = m
                .custom_attributes
                .iter()
                .find(|a| a.name == ".sculpt_face_set" || a.name == "face_set")
                .and_then(|a| match &a.values {
                    AttributeValues::Int(v) => v.get(idx).copied(),
                    _ => None,
                })
                .unwrap_or(0);
            Some(V::Int(val as i64))
        }
        "GeometryNodeToolSetFaceSet" => {
            let Some(V::Geometry(orig)) = inputs.get("Geometry") else {
                return err("missing Geometry context");
            };
            let n = orig.faces.len();
            let fs = match inputs.get("Face Set") {
                None => 1,
                Some(V::Int(i)) => match i32::try_from(*i) {
                    Ok(fs) => fs,
                    Err(_) => return err("invalid Face Set"),
                },
                Some(V::Float(f)) => {
                    let value = *f as f64;
                    if !value.is_finite()
                        || value.fract() != 0.0
                        || value < i32::MIN as f64
                        || value > i32::MAX as f64
                    {
                        return err("invalid Face Set");
                    }
                    value as i32
                }
                Some(_) => return err("invalid Face Set"),
            };
            let sel = match inputs.get("Selection") {
                None => true,
                Some(V::Bool(sel)) => *sel,
                Some(_) => return err("invalid Selection"),
            };
            let target_idx = match inputs.get("Index") {
                None => None,
                Some(V::Int(i)) => {
                    let idx = usize::try_from(*i).ok().filter(|idx| *idx < n);
                    match idx {
                        Some(idx) => Some(idx),
                        None => return err("invalid Index"),
                    }
                }
                Some(_) => return err("invalid Index"),
            };
            let mut m = orig.clone();
            let mut vals = m
                .custom_attributes
                .iter()
                .find(|a| a.name == ".sculpt_face_set")
                .and_then(|a| match &a.values {
                    AttributeValues::Int(v) if v.len() == n => Some(v.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| vec![0i32; n]);
            if sel {
                match target_idx {
                    Some(i) => vals[i] = fs,
                    None => vals.fill(fs),
                }
            }
            m.custom_attributes.retain(|a| a.name != ".sculpt_face_set");
            m.custom_attributes.push(CustomAttribute {
                name: ".sculpt_face_set".into(),
                domain: "FACE".into(),
                values: AttributeValues::Int(vals),
            });
            Some(V::Geometry(m))
        }
        "GeometryNodeToolSetSelection" => {
            let Some(V::Geometry(orig)) = inputs.get("Geometry") else {
                return err("missing Geometry context");
            };
            let n = orig.vertices.len();
            let sel = match inputs.get("Selection") {
                None => true,
                Some(V::Bool(sel)) => *sel,
                Some(_) => return err("invalid Selection"),
            };
            let target_idx = match inputs.get("Index") {
                None => None,
                Some(V::Int(i)) => {
                    let idx = usize::try_from(*i).ok().filter(|idx| *idx < n);
                    match idx {
                        Some(idx) => Some(idx),
                        None => return err("invalid Index"),
                    }
                }
                Some(_) => return err("invalid Index"),
            };
            let mut m = orig.clone();
            let mut vals = m
                .custom_attributes
                .iter()
                .find(|a| a.name == ".select_vert")
                .and_then(|a| match &a.values {
                    AttributeValues::Bool(v) if v.len() == n => Some(v.clone()),
                    _ => None,
                })
                .unwrap_or_else(|| vec![false; n]);
            match target_idx {
                Some(i) => vals[i] = sel,
                None => vals.fill(sel),
            }
            m.custom_attributes.retain(|a| a.name != ".select_vert");
            m.custom_attributes.push(CustomAttribute {
                name: ".select_vert".into(),
                domain: "POINT".into(),
                values: AttributeValues::Bool(vals),
            });
            Some(V::Geometry(m))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_geometry::Mesh;

    #[test]
    fn context_and_reference_nodes_compute_and_validate() {
        // Image texture repeat/clip sampling
        let mut inp = BTreeMap::new();
        inp.insert("Image".into(), V::Bytes(vec![255, 0, 0, 255, 0, 255, 0, 255]));
        inp.insert("Width".into(), V::Int(2));
        inp.insert("Height".into(), V::Int(1));
        inp.insert("Vector".into(), V::Vec3([0.75, 0.5, 0.0]));
        assert!(matches!(eval_context_node("GeometryNodeImageTexture", &inp), Some(V::Color([0.0, 1.0, 0.0, 1.0]))));
        inp.insert("Extension".into(), V::Text("CLIP".into()));
        inp.insert("Vector".into(), V::Vec3([1.5, 0.5, 0.0]));
        assert!(matches!(eval_context_node("GeometryNodeImageTexture", &inp), Some(V::Color([0.0, 0.0, 0.0, 0.0]))));

        // Sound frequency DFT: pure 100 Hz sine @ 1000 Hz SR over 100 samples has peak at 100 Hz, ~0 at 400 Hz
        let pcm: Vec<u8> = (0..100)
            .flat_map(|i| ((std::f64::consts::TAU * 100.0 * i as f64 / 1000.0).sin() as f32).to_le_bytes())
            .collect();
        let mut si = BTreeMap::new();
        si.insert("Samples".into(), V::Bytes(pcm));
        si.insert("Sample Rate".into(), V::Float(1000.0));
        si.insert("Low Frequency".into(), V::Float(95.0));
        si.insert("High Frequency".into(), V::Float(105.0));
        let e_hit = match eval_context_node("GeometryNodeSampleSoundFrequencies", &si) {
            Some(V::Float(v)) => v,
            other => panic!("unexpected {other:?}"),
        };
        si.insert("Low Frequency".into(), V::Float(395.0));
        si.insert("High Frequency".into(), V::Float(405.0));
        let e_miss = match eval_context_node("GeometryNodeSampleSoundFrequencies", &si) {
            Some(V::Float(v)) => v,
            other => panic!("unexpected {other:?}"),
        };
        assert!(e_hit > 0.2 && e_miss < 0.01, "hit={e_hit} miss={e_miss}");

        // Tool SetFaceSet & SetSelection mutate real mesh attributes
        let mut ti = BTreeMap::new();
        ti.insert("Geometry".into(), V::Geometry(Mesh::create_box("B", [1.0, 1.0, 1.0])));
        ti.insert("Face Set".into(), V::Int(7));
        ti.insert("Index".into(), V::Int(2));
        let V::Geometry(m) = eval_context_node("GeometryNodeToolSetFaceSet", &ti).unwrap() else { panic!() };
        let mut ri = BTreeMap::new();
        ri.insert("Geometry".into(), V::Geometry(m.clone()));
        ri.insert("Index".into(), V::Int(2));
        assert!(matches!(eval_context_node("GeometryNodeToolFaceSet", &ri), Some(V::Int(7))));

        let mut se = BTreeMap::new();
        se.insert("Geometry".into(), V::Geometry(m));
        se.insert("Selection".into(), V::Bool(true));
        se.insert("Index".into(), V::Int(3));
        let V::Geometry(ms) = eval_context_node("GeometryNodeToolSetSelection", &se).unwrap() else { panic!() };
        assert!(ms.custom_attributes.iter().any(|a| a.name == ".select_vert"));

        // Missing inputs fail closed with InvalidInput
        assert!(matches!(eval_context_node("GeometryNodeInputObject", &BTreeMap::new()), Some(V::InvalidInput(_))));
        assert!(matches!(eval_context_node("GeometryNodeTool3DCursor", &BTreeMap::new()), Some(V::InvalidInput(_))));
    }
}
