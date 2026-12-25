//! Pure-Rust Autodesk FBX 7.4/7.5 binary **scene, skeleton, skinning, and animation curve** importer.
//! Reads `Objects` (`Geometry`, `Model` `Mesh`/`LimbNode`, `Deformer` `Skin`/`Cluster`,
//! `AnimationCurve` `KeyTime`/`KeyValueFloat`) and `Connections` (`OO`/`OP`), supporting both
//! raw and zlib-compressed typed arrays.

use aether_core::AetherError;
use aether_geometry::{Face, Mesh};
use std::collections::HashMap;

#[path="codex_rigs/fbx_skin.rs"]
pub mod skin;

#[path="codex_rigs/fbx_layers_read.rs"]
mod rig_layers_read;

#[path="codex_rigs/fbx_clips.rs"]
pub mod clips;

#[path="codex_rigs/fbx_models.rs"]
pub mod models;

#[derive(Debug, Clone)]
pub struct FbxBone {
    pub id: i64,
    pub name: String,
    pub parent: Option<String>,
    pub local_translation: [f64; 3],
    pub local_rotation_deg: [f64; 3],
    pub pre_rotation_deg: [f64; 3],
    pub post_rotation_deg: [f64; 3],
    pub rotation_pivot: [f64; 3],
    pub scaling_pivot: [f64; 3],
    pub rotation_order: i32,
    pub local_scale: [f64; 3],
}

#[derive(Debug, Clone)]
pub struct FbxCluster {
    pub bone_name: String,
    pub indexes: Vec<i32>,
    pub weights: Vec<f64>,
    /// Row-vector layout as stored in the FBX. Reference mesh and link binds are distinct.
    pub transform: [f64; 16],
    pub transform_link: [f64; 16],
}

#[derive(Debug, Clone)]
pub struct FbxAnimCurve {
    pub target_bone: String,
    pub property: String,
    pub axis: String,
    /// Times in seconds (`KeyTime / 46186158000.0`).
    pub times_sec: Vec<f64>,
    pub values: Vec<f64>,
}

#[derive(Debug, Clone)]
pub struct FbxMaterial {
    pub name: String,
    pub diffuse_color: [f64; 3],
    pub shininess: f64,
}

#[derive(Debug, Clone)]
pub struct FbxBlendShape {
    pub name: String,
    pub indexes: Vec<i32>,
    pub vertex_deltas: Vec<[f64; 3]>,
    pub deform_percent: f64,
}

#[derive(Debug, Clone)]
pub struct FbxConstraint {
    pub id:i64,
    pub name:String,
    pub kind:String,
    pub active:bool,
    /// FBX percentage, typically in [0,100].
    pub weight:f64,
    /// Keep original property names and model IDs for multi-target links.
    pub links: Vec<(String,i64)>,
}

#[derive(Debug, Clone)]
pub struct FbxScene {
    pub constraints:Vec<FbxConstraint>,
    pub meshes: Vec<Mesh>,
    pub bones: Vec<FbxBone>,
    pub clusters: Vec<FbxCluster>,
    pub anim_curves: Vec<FbxAnimCurve>,
    pub materials: Vec<FbxMaterial>,
    pub blend_shapes: Vec<FbxBlendShape>,
}

const FBX_TICKS_PER_SEC: f64 = 46_186_158_000.0;

#[derive(Clone)]
enum Val {
    I32(i32),
    I64(i64),
    F32(f32),
    F64(f64),
    Str(String),
    I32Arr(Vec<i32>),
    I64Arr(Vec<i64>),
    F32Arr(Vec<f32>),
    F64Arr(Vec<f64>),
    Other,
}

impl Val {
    fn as_i64(&self) -> Option<i64> {
        match *self {
            Val::I64(v) => Some(v),
            Val::I32(v) => Some(v as i64),
            _ => None,
        }
    }
    fn as_f64(&self) -> Option<f64> {
        match *self {
            Val::F64(v) => Some(v),
            Val::F32(v) => Some(v as f64),
            Val::I32(v) => Some(v as f64),
            Val::I64(v) => Some(v as f64),
            _ => None,
        }
    }
    fn as_str(&self) -> Option<&str> {
        match self {
            Val::Str(s) => Some(s.as_str()),
            _ => None,
        }
    }
}

struct Node {
    name: String,
    props: Vec<Val>,
    children: Vec<Node>,
}

fn read_array_raw(b: &[u8], off: &mut usize, elem_sz: usize) -> Option<(usize, Vec<u8>)> {
    let count = u32::from_le_bytes(b.get(*off..*off + 4)?.try_into().ok()?) as usize;
    let enc = u32::from_le_bytes(b.get(*off + 4..*off + 8)?.try_into().ok()?);
    let clen = u32::from_le_bytes(b.get(*off + 8..*off + 12)?.try_into().ok()?) as usize;
    *off += 12;
    let expected = count.checked_mul(elem_sz)?;
    if enc == 0 {
        let sl = b.get(*off..*off + expected)?;
        *off += expected;
        Some((count, sl.to_vec()))
    } else if enc == 1 {
        let comp = b.get(*off..*off + clen)?;
        *off += clen;
        let dec = crate::zlib_decompress(comp, expected + 64).ok()?;
        Some((count, dec))
    } else {
        None
    }
}

fn read_prop(b: &[u8], off: &mut usize) -> Option<Val> {
    let tag = *b.get(*off)?;
    *off += 1;
    match tag {
        b'C' => {
            let v = b.get(*off)? & 1;
            *off += 1;
            Some(Val::I32(v.into()))
        }
        b'Y' => {
            let v = i16::from_le_bytes(b.get(*off..*off+2)?.try_into().ok()?);
            *off += 2;
            Some(Val::I32(v.into()))
        }
        b'I' => {
            let v = i32::from_le_bytes(b.get(*off..*off + 4)?.try_into().ok()?);
            *off += 4;
            Some(Val::I32(v))
        }
        b'L' => {
            let v = i64::from_le_bytes(b.get(*off..*off + 8)?.try_into().ok()?);
            *off += 8;
            Some(Val::I64(v))
        }
        b'F' => {
            let v = f32::from_le_bytes(b.get(*off..*off + 4)?.try_into().ok()?);
            *off += 4;
            Some(Val::F32(v))
        }
        b'D' => {
            let v = f64::from_le_bytes(b.get(*off..*off + 8)?.try_into().ok()?);
            *off += 8;
            Some(Val::F64(v))
        }
        b'S' | b'R' => {
            let len = u32::from_le_bytes(b.get(*off..*off + 4)?.try_into().ok()?) as usize;
            *off += 4;
            let sl = b.get(*off..*off + len)?;
            *off += len;
            if tag == b'S' {
                let clean = sl.split(|&c| c == 0).next().unwrap_or(sl);
                Some(Val::Str(String::from_utf8_lossy(clean).into_owned()))
            } else {
                Some(Val::Other)
            }
        }
        b'i' => {
            let (n, raw) = read_array_raw(b, off, 4)?;
            let arr = (0..n).filter_map(|i| raw.get(i * 4..i * 4 + 4).map(|s| i32::from_le_bytes(s.try_into().unwrap()))).collect();
            Some(Val::I32Arr(arr))
        }
        b'l' => {
            let (n, raw) = read_array_raw(b, off, 8)?;
            let arr = (0..n).filter_map(|i| raw.get(i * 8..i * 8 + 8).map(|s| i64::from_le_bytes(s.try_into().unwrap()))).collect();
            Some(Val::I64Arr(arr))
        }
        b'f' => {
            let (n, raw) = read_array_raw(b, off, 4)?;
            let arr = (0..n).filter_map(|i| raw.get(i * 4..i * 4 + 4).map(|s| f32::from_le_bytes(s.try_into().unwrap()))).collect();
            Some(Val::F32Arr(arr))
        }
        b'd' => {
            let (n, raw) = read_array_raw(b, off, 8)?;
            let arr = (0..n).filter_map(|i| raw.get(i * 8..i * 8 + 8).map(|s| f64::from_le_bytes(s.try_into().unwrap()))).collect();
            Some(Val::F64Arr(arr))
        }
        b'b' | b'c' => {
            let _ = read_array_raw(b, off, 1)?;
            Some(Val::Other)
        }
        _ => None,
    }
}

fn parse_node(b: &[u8], pos: &mut usize, is_v75: bool) -> Option<Option<Node>> {
    let hdr_sz = if is_v75 { 25 } else { 13 };
    if *pos + hdr_sz > b.len() {
        return None;
    }
    let (end_off, num_props, prop_len, name_len, mut p) = if is_v75 {
        let eo = u64::from_le_bytes(b[*pos..*pos + 8].try_into().ok()?);
        let np = u64::from_le_bytes(b[*pos + 8..*pos + 16].try_into().ok()?);
        let pl = u64::from_le_bytes(b[*pos + 16..*pos + 24].try_into().ok()?);
        (eo, np, pl, b[*pos + 24] as usize, *pos + 25)
    } else {
        let eo = u32::from_le_bytes(b[*pos..*pos + 4].try_into().ok()?) as u64;
        let np = u32::from_le_bytes(b[*pos + 4..*pos + 8].try_into().ok()?) as u64;
        let pl = u32::from_le_bytes(b[*pos + 8..*pos + 12].try_into().ok()?) as u64;
        (eo, np, pl, b[*pos + 12] as usize, *pos + 13)
    };
    if end_off == 0 {
        *pos += hdr_sz;
        return Some(None);
    }
    let end_usize = end_off as usize;
    if end_usize > b.len() || p + name_len > b.len() {
        return None;
    }
    let name = String::from_utf8_lossy(&b[p..p + name_len]).into_owned();
    p += name_len;
    let props_end = (p + prop_len as usize).min(end_usize);
    let mut props = Vec::with_capacity(num_props.min(64) as usize);
    let mut pp = p;
    for _ in 0..num_props {
        if pp >= props_end {
            break;
        }
        if let Some(v) = read_prop(b, &mut pp) {
            props.push(v);
        } else {
            break;
        }
    }
    let mut child_pos = props_end;
    let mut children = Vec::new();
    while child_pos + hdr_sz <= end_usize {
        match parse_node(b, &mut child_pos, is_v75) {
            Some(Some(ch)) => children.push(ch),
            Some(None) => break,
            None => break,
        }
    }
    *pos = end_usize;
    Some(Some(Node { name, props, children }))
}

fn find_child<'a>(n: &'a Node, name: &str) -> Option<&'a Node> {
    n.children.iter().find(|c| c.name == name)
}

/// Import full scene (meshes, `LimbNode` bone hierarchy, `Skin`/`Cluster` weights, and `AnimationCurve` channels)
/// from an Autodesk FBX 7.4/7.5 binary buffer.
pub fn import_fbx_scene(bytes: &[u8]) -> Result<FbxScene, AetherError> {
    const MAGIC: &[u8] = b"Kaydara FBX Binary  \x00\x1a\x00";
    if bytes.len() < 27 || &bytes[0..23] != MAGIC {
        return Err(AetherError::ParseError("Invalid FBX binary magic".into()));
    }
    let version = u32::from_le_bytes(bytes[23..27].try_into().unwrap());
    let is_v75 = version >= 7500;
    let mut pos = 27usize;
    let mut roots = Vec::new();
    while let Some(Some(n)) = parse_node(bytes, &mut pos, is_v75) {
        roots.push(n);
    }

    let mut constraints = Vec::new();
    let mut meshes = Vec::new();
    let mut raw_bones: HashMap<i64, FbxBone> = HashMap::new();
    let mut raw_clusters: HashMap<i64, FbxCluster> = HashMap::new();
    let mut raw_curves: HashMap<i64, (Vec<f64>, Vec<f64>)> = HashMap::new();
    let mut curve_node_props: HashMap<i64, String> = HashMap::new();
    let mut materials: Vec<FbxMaterial> = Vec::new();
    let mut raw_shapes: HashMap<i64, (String, Vec<i32>, Vec<[f64; 3]>)> = HashMap::new();
    let mut channel_pct: HashMap<i64, f64> = HashMap::new();
    let mut oo_parent: HashMap<i64, Vec<i64>> = HashMap::new();
    let mut op_links: Vec<(i64, i64, String)> = Vec::new();

    if let Some(objs) = roots.iter().find(|n| n.name == "Objects") {
        for obj in &objs.children {
            let id = obj.props.first().and_then(Val::as_i64).unwrap_or(0);
            let nm = obj.props.get(1).and_then(Val::as_str).unwrap_or("").to_string();
            let ty = obj.props.get(2).and_then(Val::as_str).unwrap_or("");
            match obj.name.as_str() {
                "Constraint" => {
                    let mut constraint=FbxConstraint{
                        id,name:nm,kind:find_child(obj,"Type").and_then(|n|n.props.first())
                            .and_then(Val::as_str).unwrap_or(ty).to_owned(),
                        active:true,weight:100.,links:Vec::new(),
                    };
                    if let Some(properties)=find_child(obj,"Properties70"){
                        for prop in properties.children.iter().filter(|n|n.name=="P"){
                            if let Some(value)=prop.props.get(4).and_then(Val::as_f64){
                                match prop.props.first().and_then(Val::as_str){
                                    Some("Active")=>constraint.active=value!=0.,
                                    Some("Weight")=>constraint.weight=value,
                                    _=>{}
                                }
                            }
                        }
                    }
                    constraints.push(constraint);
                }
                "Geometry" if ty == "Shape" => {
                    let indexes = find_child(obj, "Indexes").and_then(|c| c.props.first()).and_then(|v| match v {
                        Val::I32Arr(a) => Some(a.clone()),
                        _ => None,
                    }).unwrap_or_default();
                    let deltas = find_child(obj, "Vertices").and_then(|c| c.props.first()).and_then(|v| match v {
                        Val::F64Arr(a) => Some(a.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect()),
                        _ => None,
                    }).unwrap_or_default();
                    raw_shapes.insert(id, (if nm.is_empty() { "Shape".into() } else { nm }, indexes, deltas));
                }
                "Geometry" => {
                    let vs_opt = find_child(obj, "Vertices").and_then(|c| c.props.first()).and_then(|v| match v {
                        Val::F64Arr(a) => Some(a.clone()),
                        _ => None,
                    });
                    let pi_opt = find_child(obj, "PolygonVertexIndex").and_then(|c| c.props.first()).and_then(|v| match v {
                        Val::I32Arr(a) => Some(a.clone()),
                        _ => None,
                    });
                    if let (Some(vf), Some(pi)) = (vs_opt, pi_opt) {
                        let verts: Vec<[f64; 3]> = vf.chunks_exact(3).map(|c| [c[0], c[1], c[2]]).collect();
                        let mut faces = Vec::new();
                        let mut cur = Vec::new();
                        for idx in pi {
                            if idx < 0 {
                                let r = (!idx) as usize;
                                if r < verts.len() { cur.push(r as u32); }
                                if cur.len() >= 3 {
                                    faces.push(Face { vertices: std::mem::take(&mut cur), material_index: 0, smooth: false });
                                } else {
                                    cur.clear();
                                }
                            } else if (idx as usize) < verts.len() {
                                cur.push(idx as u32);
                            }
                        }
                        if !verts.is_empty() && !faces.is_empty() {
                            if let Some(Val::I32Arr(slots))=find_child(obj,"LayerElementMaterial")
                                .and_then(|layer|find_child(layer,"Materials")).and_then(|c|c.props.first()){
                                if slots.len()==faces.len() || slots.len()==1 {
                                    for (i,face) in faces.iter_mut().enumerate(){
                                        face.material_index=slots[i%slots.len()].max(0) as u32;
                                    }
                                }
                            }
                            let mut mesh=Mesh::new(if nm.is_empty() { "FbxMesh".into() } else { nm }, verts, faces);
                            rig_layers_read::read(&mut mesh,obj)?;
                            meshes.push(mesh);
                        }
                    }
                }
                "Model" if ty == "LimbNode" => {
                    let mut tr = [0.0; 3];
                    let mut rot = [0.0; 3];
                    let mut pre_rot = [0.0; 3];
                    let mut post_rot = [0.0; 3];
                    let mut r_piv = [0.0; 3];
                    let mut s_piv = [0.0; 3];
                    let mut r_ord = 0i32;
                    let mut scl = [1.0; 3];
                    if let Some(p70) = find_child(obj, "Properties70") {
                        for p in &p70.children {
                            let pn = p.props.first().and_then(Val::as_str).unwrap_or("");
                            if pn == "RotationOrder" {
                                if let Some(o) = p.props.get(4).and_then(Val::as_i64) {
                                    r_ord = o as i32;
                                }
                            }
                            let x = p.props.get(4).and_then(Val::as_f64);
                            let y = p.props.get(5).and_then(Val::as_f64);
                            let z = p.props.get(6).and_then(Val::as_f64);
                            if let (Some(x), Some(y), Some(z)) = (x, y, z) {
                                match pn {
                                    "Lcl Translation" => tr = [x, y, z],
                                    "Lcl Rotation" => rot = [x, y, z],
                                    "PreRotation" => pre_rot = [x, y, z],
                                    "PostRotation" => post_rot = [x, y, z],
                                    "RotationPivot" => r_piv = [x, y, z],
                                    "ScalingPivot" => s_piv = [x, y, z],
                                    "Lcl Scaling" => scl = [x, y, z],
                                    _ => {}
                                }
                            }
                        }
                    }
                    raw_bones.insert(id, FbxBone {
                        id,
                        name: nm,
                        parent: None,
                        local_translation: tr,
                        local_rotation_deg: rot,
                        pre_rotation_deg: pre_rot,
                        post_rotation_deg: post_rot,
                        rotation_pivot: r_piv,
                        scaling_pivot: s_piv,
                        rotation_order: r_ord,
                        local_scale: scl,
                    });
                }
                "Deformer" if ty == "BlendShapeChannel" => {
                    let pct = find_child(obj, "DeformPercent").and_then(|c| c.props.first()).and_then(Val::as_f64).unwrap_or(0.0);
                    channel_pct.insert(id, pct);
                }
                "Deformer" if ty == "Cluster" => {
                    let indexes = find_child(obj, "Indexes").and_then(|c| c.props.first()).and_then(|v| match v {
                        Val::I32Arr(a) => Some(a.clone()),
                        _ => None,
                    }).unwrap_or_default();
                    let weights = find_child(obj, "Weights").and_then(|c| c.props.first()).and_then(|v| match v {
                        Val::F64Arr(a) => Some(a.clone()),
                        _ => None,
                    }).unwrap_or_default();
                    let read_matrix = |key| -> Result<[f64;16], AetherError> {
                        let mut m=[0.;16]; for i in [0,5,10,15] {m[i]=1.;}
                        if let Some(node)=find_child(obj,key) {
                            match node.props.first(){
                                Some(Val::F64Arr(v)) if v.len()==16 && v.iter().all(|x|x.is_finite()) => m.copy_from_slice(v),
                                _=>return Err(AetherError::ParseError(format!("Invalid cluster {key} matrix")))
                            }
                        }
                        Ok(m)
                    };
                    if indexes.len()!=weights.len() || indexes.iter().any(|&i|i<0) || weights.iter().any(|&v|!v.is_finite()||v<0.) {
                        return Err(AetherError::ParseError("Invalid skin cluster indexes/weights".into()));
                    }
                    raw_clusters.insert(id,FbxCluster{bone_name:nm,indexes,weights,transform:read_matrix("Transform")?,transform_link:read_matrix("TransformLink")?});
                }
                "AnimationCurve" => {
                    let times = find_child(obj, "KeyTime").and_then(|c| c.props.first()).and_then(|v| match v {
                        Val::I64Arr(a) => Some(a.iter().map(|&t| t as f64 / FBX_TICKS_PER_SEC).collect()),
                        _ => None,
                    }).unwrap_or_default();
                    let values = find_child(obj, "KeyValueFloat").and_then(|c| c.props.first()).and_then(|v| match v {
                        Val::F32Arr(a) => Some(a.iter().map(|&x| x as f64).collect()),
                        Val::F64Arr(a) => Some(a.clone()),
                        _ => None,
                    }).unwrap_or_default();
                    raw_curves.insert(id, (times, values));
                }
                "AnimationCurveNode" => {
                    curve_node_props.insert(id, nm);
                }
                "Material" => {
                    let mut diffuse_color = [0.8, 0.8, 0.8];
                    let mut shininess = 20.0;
                    if let Some(p70) = find_child(obj, "Properties70") {
                        for p in &p70.children {
                            let pn = p.props.first().and_then(Val::as_str).unwrap_or("");
                            if pn == "DiffuseColor" {
                                if let (Some(r), Some(g), Some(b)) = (p.props.get(4).and_then(Val::as_f64), p.props.get(5).and_then(Val::as_f64), p.props.get(6).and_then(Val::as_f64)) {
                                    diffuse_color = [r, g, b];
                                }
                            } else if pn == "Shininess" || pn == "ShininessExponent" {
                                if let Some(v) = p.props.get(4).and_then(Val::as_f64) {
                                    shininess = v;
                                }
                            }
                        }
                    }
                    materials.push(FbxMaterial { name: nm, diffuse_color, shininess });
                }
                _ => {}
            }
        }
    }

    if let Some(conns) = roots.iter().find(|n| n.name == "Connections") {
        for c in &conns.children {
            let kind = c.props.first().and_then(Val::as_str).unwrap_or("");
            let child = c.props.get(1).and_then(Val::as_i64).unwrap_or(0);
            let parent = c.props.get(2).and_then(Val::as_i64).unwrap_or(0);
            if kind == "OO" {
                oo_parent.entry(child).or_default().push(parent);
            } else if kind == "OP" {
                let prop = c.props.get(3).and_then(Val::as_str).unwrap_or("").to_string();
                op_links.push((child, parent, prop));
            }
        }
    }

    for c in &mut constraints {
        for &(src,dst,ref prop) in &op_links {
            if dst==c.id {c.links.push((prop.clone(),src))}
            else if src==c.id {c.links.push((prop.clone(),dst))}
        }
    }
    let bone_names: HashMap<i64, String> = raw_bones.iter().map(|(&id, b)| (id, b.name.clone())).collect();
    let mut bones = Vec::with_capacity(raw_bones.len());
    for (id, mut b) in raw_bones {
        if let Some(parents) = oo_parent.get(&id) {
            for &pid in parents {
                if let Some(pn) = bone_names.get(&pid) {
                    b.parent = Some(pn.clone());
                    break;
                }
            }
        }
        bones.push(b);
    }
    bones.sort_by(|a, b| a.name.cmp(&b.name));

    // Attach bone names to clusters via OO links (bone -> cluster).
    let mut cluster_bone: HashMap<i64, String> = HashMap::new();
    for (&child_id, parents) in &oo_parent {
        if let Some(bn) = bone_names.get(&child_id) {
            for &pid in parents {
                if raw_clusters.contains_key(&pid) {
                    cluster_bone.insert(pid, bn.clone());
                }
            }
        }
    }
    let mut clusters = Vec::with_capacity(raw_clusters.len());
    for (cid, mut cl) in raw_clusters {
        if let Some(bn) = cluster_bone.get(&cid) {
            cl.bone_name = bn.clone();
        }
        clusters.push(cl);
    }
    clusters.sort_by(|a, b| a.bone_name.cmp(&b.bone_name));

    // Resolve AnimationCurve -> AnimationCurveNode -> Model(bone) via OP links.
    let mut node_to_bone: HashMap<i64, (String, String)> = HashMap::new();
    for (child, parent, prop) in &op_links {
        if curve_node_props.contains_key(child) {
            if let Some(bn) = bone_names.get(parent) {
                node_to_bone.insert(*child, (bn.clone(), prop.clone()));
            }
        }
    }
    let mut anim_curves = Vec::new();
    for (child, parent, prop) in &op_links {
        if let (Some((times, values)), Some((bn, target_prop))) = (raw_curves.get(child), node_to_bone.get(parent)) {
            anim_curves.push(FbxAnimCurve {
                target_bone: bn.clone(),
                property: target_prop.clone(),
                axis: prop.clone(),
                times_sec: times.clone(),
                values: values.clone(),
            });
        }
    }
    anim_curves.sort_by(|a, b| (&a.target_bone, &a.property, &a.axis).cmp(&(&b.target_bone, &b.property, &b.axis)));

    let mut blend_shapes = Vec::with_capacity(raw_shapes.len());
    for (sid, (sname, indexes, vertex_deltas)) in raw_shapes {
        let mut deform_percent = 0.0;
        if let Some(parents) = oo_parent.get(&sid) {
            for &pid in parents {
                if let Some(&pct) = channel_pct.get(&pid) {
                    deform_percent = pct;
                    break;
                }
            }
        }
        blend_shapes.push(FbxBlendShape { name: sname, indexes, vertex_deltas, deform_percent });
    }
    blend_shapes.sort_by(|a, b| a.name.cmp(&b.name));

    materials.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(FbxScene { constraints, meshes, bones, clusters, anim_curves, materials, blend_shapes })
}

fn mat4_mul(a: [[f64; 4]; 4], b: [[f64; 4]; 4]) -> [[f64; 4]; 4] {
    let mut o = [[0.0; 4]; 4];
    for r in 0..4 {
        for c in 0..4 {
            o[r][c] = (0..4).map(|k| a[r][k] * b[k][c]).sum();
        }
    }
    o
}

fn mat4_trans(t: [f64; 3]) -> [[f64; 4]; 4] {
    [
        [1.0, 0.0, 0.0, t[0]],
        [0.0, 1.0, 0.0, t[1]],
        [0.0, 0.0, 1.0, t[2]],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn mat4_scale(s: [f64; 3]) -> [[f64; 4]; 4] {
    [
        [s[0], 0.0, 0.0, 0.0],
        [0.0, s[1], 0.0, 0.0],
        [0.0, 0.0, s[2], 0.0],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

fn rot_axis(axis: usize, deg: f64) -> [[f64; 4]; 4] {
    let (s, c) = deg.to_radians().sin_cos();
    match axis {
        0 => [[1.0, 0.0, 0.0, 0.0], [0.0, c, -s, 0.0], [0.0, s, c, 0.0], [0.0, 0.0, 0.0, 1.0]],
        1 => [[c, 0.0, s, 0.0], [0.0, 1.0, 0.0, 0.0], [-s, 0.0, c, 0.0], [0.0, 0.0, 0.0, 1.0]],
        _ => [[c, -s, 0.0, 0.0], [s, c, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]],
    }
}

fn mat4_euler_fbx(deg: [f64; 3], order: i32) -> [[f64; 4]; 4] {
    let rx = rot_axis(0, deg[0]);
    let ry = rot_axis(1, deg[1]);
    let rz = rot_axis(2, deg[2]);
    // FBX RotationOrder: 0=XYZ(Rz*Ry*Rx), 1=XZY, 2=YZX, 3=YXZ, 4=ZXY, 5=ZYX
    match order {
        1 => mat4_mul(ry, mat4_mul(rz, rx)),
        2 => mat4_mul(rx, mat4_mul(rz, ry)),
        3 => mat4_mul(rz, mat4_mul(rx, ry)),
        4 => mat4_mul(ry, mat4_mul(rx, rz)),
        5 => mat4_mul(rx, mat4_mul(ry, rz)),
        _ => mat4_mul(rz, mat4_mul(ry, rx)),
    }
}

/// Exact Autodesk FBX local transform chain: `T * Rp * Rpre * R * Rpost^-1 * Rp^-1 * Sp * S * Sp^-1`.
pub fn fbx_bone_local_matrix(bone: &FbxBone) -> [[f64; 4]; 4] {
    let t = mat4_trans(bone.local_translation);
    let rp = mat4_trans(bone.rotation_pivot);
    let rp_inv = mat4_trans([-bone.rotation_pivot[0], -bone.rotation_pivot[1], -bone.rotation_pivot[2]]);
    let rpre = mat4_euler_fbx(bone.pre_rotation_deg, 0);
    let r = mat4_euler_fbx(bone.local_rotation_deg, bone.rotation_order);
    let post = mat4_euler_fbx(bone.post_rotation_deg, 0);
    let rpost = std::array::from_fn(|i|std::array::from_fn(|j|post[j][i]));
    let sp = mat4_trans(bone.scaling_pivot);
    let sp_inv = mat4_trans([-bone.scaling_pivot[0], -bone.scaling_pivot[1], -bone.scaling_pivot[2]]);
    let s = mat4_scale(bone.local_scale);
    let rot_part = mat4_mul(rp, mat4_mul(rpre, mat4_mul(r, mat4_mul(rpost, rp_inv))));
    let scl_part = mat4_mul(sp, mat4_mul(s, sp_inv));
    mat4_mul(t, mat4_mul(rot_part, scl_part))
}

fn lerp3(a: [f64; 3], b: [f64; 3], t: f64) -> [f64; 3] {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn aim_matrix(pos: [f64; 3], target: [f64; 3]) -> [[f64; 4]; 4] {
    let mut f = [target[0] - pos[0], target[1] - pos[1], target[2] - pos[2]];
    let fl = (f[0] * f[0] + f[1] * f[1] + f[2] * f[2]).sqrt().max(1e-12);
    f = [f[0] / fl, f[1] / fl, f[2] / fl];
    let up_h = if f[2].abs() > 0.98 { [0.0, 1.0, 0.0] } else { [0.0, 0.0, 1.0] };
    let mut r = [
        f[1] * up_h[2] - f[2] * up_h[1],
        f[2] * up_h[0] - f[0] * up_h[2],
        f[0] * up_h[1] - f[1] * up_h[0],
    ];
    let rl = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt().max(1e-12);
    r = [r[0] / rl, r[1] / rl, r[2] / rl];
    let u = [
        r[1] * f[2] - r[2] * f[1],
        r[2] * f[0] - r[0] * f[2],
        r[0] * f[1] - r[1] * f[0],
    ];
    [
        [r[0], u[0], f[0], pos[0]],
        [r[1], u[1], f[1], pos[1]],
        [r[2], u[2], f[2], pos[2]],
        [0.0, 0.0, 0.0, 1.0],
    ]
}

/// Evaluate FBX bone hierarchy world matrices (including pivots/PreRotation/PostRotation)
/// and solve active `Position`/`Point`, `Rotation`, `Parent`, `Scale`, and `Aim` constraints.
pub fn evaluate_fbx_constraints(
    scene: &FbxScene,
) -> Result<std::collections::BTreeMap<String, [[f64; 4]; 4]>, AetherError> {
    let by_name: std::collections::BTreeMap<&str, &FbxBone> = scene.bones.iter().map(|b| (b.name.as_str(), b)).collect();
    let by_id: std::collections::BTreeMap<i64, &str> = scene.bones.iter().map(|b| (b.id, b.name.as_str())).collect();
    let mut world = std::collections::BTreeMap::<String, [[f64; 4]; 4]>::new();
    let mut visiting = std::collections::BTreeSet::<String>::new();
    fn eval_bone(
        name: &str,
        by_name: &std::collections::BTreeMap<&str, &FbxBone>,
        world: &mut std::collections::BTreeMap<String, [[f64; 4]; 4]>,
        visiting: &mut std::collections::BTreeSet<String>,
    ) -> Result<[[f64; 4]; 4], AetherError> {
        if let Some(&m) = world.get(name) {
            return Ok(m);
        }
        if !visiting.insert(name.to_owned()) {
            return Err(AetherError::ParseError("Cyclic FBX bone hierarchy".into()));
        }
        let b = by_name[name];
        let local = fbx_bone_local_matrix(b);
        let m = match b.parent.as_deref() {
            Some(pn) if by_name.contains_key(pn) => mat4_mul(eval_bone(pn, by_name, world, visiting)?, local),
            _ => local,
        };
        visiting.remove(name);
        world.insert(name.to_owned(), m);
        Ok(m)
    }
    for b in &scene.bones {
        eval_bone(&b.name, &by_name, &mut world, &mut visiting)?;
    }
    for c in &scene.constraints {
        if !c.active {
            continue;
        }
        let w = (c.weight / 100.0).clamp(0.0, 1.0);
        if w == 0.0 {
            continue;
        }
        let mut constrained = None;
        let mut source = None;
        for (prop, id) in &c.links {
            let Some(&nm) = by_id.get(id) else { continue };
            let pl = prop.to_ascii_lowercase();
            if pl.contains("constrained") || pl.contains("child") {
                constrained = Some(nm.to_owned());
            } else if pl.contains("source") || pl.contains("parent") || pl.contains("target") {
                source = Some(nm.to_owned());
            }
        }
        let (Some(dst_name), Some(src_name)) = (constrained, source) else { continue };
        let mut dm = world[&dst_name];
        let sm = world[&src_name];
        let kind = c.kind.to_ascii_lowercase();
        if kind.contains("position") || kind.contains("point") {
            let p = lerp3([dm[0][3], dm[1][3], dm[2][3]], [sm[0][3], sm[1][3], sm[2][3]], w);
            dm[0][3] = p[0];
            dm[1][3] = p[1];
            dm[2][3] = p[2];
        } else if kind.contains("parent") {
            for r in 0..3 {
                for col in 0..4 {
                    dm[r][col] = dm[r][col] * (1.0 - w) + sm[r][col] * w;
                }
            }
        } else if kind.contains("rotation") {
            for r in 0..3 {
                for col in 0..3 {
                    dm[r][col] = dm[r][col] * (1.0 - w) + sm[r][col] * w;
                }
            }
        } else if kind.contains("aim") {
            let am = aim_matrix([dm[0][3], dm[1][3], dm[2][3]], [sm[0][3], sm[1][3], sm[2][3]]);
            for r in 0..3 {
                for col in 0..3 {
                    dm[r][col] = dm[r][col] * (1.0 - w) + am[r][col] * w;
                }
            }
        } else if kind.contains("scale") {
            let s_len = |m: [[f64; 4]; 4], col: usize| -> f64 {
                (m[0][col] * m[0][col] + m[1][col] * m[1][col] + m[2][col] * m[2][col]).sqrt().max(1e-12)
            };
            for col in 0..3 {
                let d_l = s_len(dm, col);
                let s_l = s_len(sm, col);
                let ratio = (d_l * (1.0 - w) + s_l * w) / d_l;
                for r in 0..3 {
                    dm[r][col] *= ratio;
                }
            }
        }
        world.insert(dst_name, dm);
    }
    Ok(world)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fbx_pivots_and_constraint_solver_work() {
        let root = FbxBone {
            id: 1, name: "Root".into(), parent: None,
            local_translation: [2.0, 0.0, 0.0],
            local_rotation_deg: [0.0, 0.0, 90.0],
            pre_rotation_deg: [0.0, 0.0, 0.0],
            post_rotation_deg: [0.0, 0.0, 0.0],
            rotation_pivot: [1.0, 0.0, 0.0],
            scaling_pivot: [0.0; 3],
            rotation_order: 0,
            local_scale: [1.0; 3],
        };
        let m = fbx_bone_local_matrix(&root);
        // Point (1,0,0) stays at rotation pivot -> world (3,0,0); origin rotates around pivot (1,0,0) -> (1,-1,0) + (2,0,0) = (3,-1,0)
        assert!((m[0][3] - 3.0).abs() < 1e-9 && (m[1][3] + 1.0).abs() < 1e-9);

        let src = FbxBone {
            id: 2, name: "Target".into(), parent: None,
            local_translation: [10.0, 0.0, 4.0],
            local_rotation_deg: [0.0; 3], pre_rotation_deg: [0.0; 3], post_rotation_deg: [0.0; 3],
            rotation_pivot: [0.0; 3], scaling_pivot: [0.0; 3], rotation_order: 0, local_scale: [1.0; 3],
        };
        let scene = FbxScene {
            constraints: vec![FbxConstraint {
                id: 10, name: "PosC".into(), kind: "Position".into(), active: true, weight: 50.0,
                links: vec![("Constrained object (Child)".into(), 1), ("Source".into(), 2)],
            }],
            meshes: vec![], bones: vec![root, src], clusters: vec![], anim_curves: vec![], materials: vec![], blend_shapes: vec![],
        };
        let w = evaluate_fbx_constraints(&scene).unwrap();
        let rm = w["Root"];
        assert!((rm[0][3] - 6.5).abs() < 1e-9 && (rm[2][3] - 2.0).abs() < 1e-9);
    }
}
