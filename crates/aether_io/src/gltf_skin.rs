//! Pure-Rust binary glTF 2.0 (`.glb`) **skeletal rigging & skinning** exporter
//! (`skins`, `JOINTS_0`, `WEIGHTS_0`, `inverseBindMatrices`, and quaternion bone rotation keyframes),
//! verified directly by Blender 5.2.2 LTS `bpy.ops.import_scene.gltf`.

use aether_geometry::Mesh;
use aether_rigging::{Armature, SkinWeights};

pub struct GlbSkinItem<'a> {
    pub name: &'a str,
    pub mesh: &'a Mesh,
    pub armature: &'a Armature,
    pub weights: &'a SkinWeights,
    /// Optional `(time_sec, bone_index, [qx, qy, qz, qw])` rotation keyframes.
    pub bone_rot_keys: &'a [(f32, usize, [f32; 4])],
}

pub fn export_skinned_glb(item: &GlbSkinItem<'_>) -> Vec<u8> {
    let tri = item.mesh.triangulate();
    let nv = item.mesh.vertices.len();
    let nb = item.armature.bones.len();

    let mut bin = Vec::<u8>::new();
    let mut bvs = Vec::<String>::new();
    let mut accs = Vec::<String>::new();

    // 0. POSITION
    let pos_off = bin.len() as u32;
    let mut min_p = [f32::INFINITY; 3];
    let mut max_p = [f32::NEG_INFINITY; 3];
    for &v in &item.mesh.vertices {
        let fv = [v[0] as f32, v[1] as f32, v[2] as f32];
        for k in 0..3 {
            min_p[k] = min_p[k].min(fv[k]);
            max_p[k] = max_p[k].max(fv[k]);
            bin.extend_from_slice(&fv[k].to_le_bytes());
        }
    }
    let pos_len = bin.len() as u32 - pos_off;
    bvs.push(format!(r#"{{"buffer":0,"byteOffset":{pos_off},"byteLength":{pos_len},"target":34962}}"#));
    accs.push(format!(r#"{{"bufferView":0,"componentType":5126,"count":{nv},"type":"VEC3","min":[{},{},{}],"max":[{},{},{}]}}"#,
        min_p[0], min_p[1], min_p[2], max_p[0], max_p[1], max_p[2]));

    // 1. NORMAL
    let norm_off = bin.len() as u32;
    for i in 0..nv {
        let n = item.mesh.vertex_normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]);
        for c in n { bin.extend_from_slice(&(c as f32).to_le_bytes()); }
    }
    let norm_len = bin.len() as u32 - norm_off;
    bvs.push(format!(r#"{{"buffer":0,"byteOffset":{norm_off},"byteLength":{norm_len},"target":34962}}"#));
    accs.push(format!(r#"{{"bufferView":1,"componentType":5126,"count":{nv},"type":"VEC3"}}"#));

    // 2. JOINTS_0 (UNSIGNED_SHORT VEC4)
    let j_off = bin.len() as u32;
    let w_start_vals: Vec<([u16; 4], [f32; 4])> = (0..nv).map(|vi| {
        let mut js = [0u16; 4];
        let mut ws = [0.0_f32; 4];
        if let Some(infs) = item.weights.vertex_influences.get(vi) {
            let mut sum = 0.0_f32;
            for (slot, &(bi, w)) in infs.iter().filter(|&&(bi, _)| bi < nb).take(4).enumerate() {
                js[slot] = bi as u16;
                ws[slot] = w as f32;
                sum += w as f32;
            }
            if sum > 1e-6 {
                for w in &mut ws { *w /= sum; }
            } else {
                ws[0] = 1.0;
            }
        } else {
            ws[0] = 1.0;
        }
        (js, ws)
    }).collect();
    for (js, _) in &w_start_vals {
        for &j in js { bin.extend_from_slice(&j.to_le_bytes()); }
    }
    let j_len = bin.len() as u32 - j_off;
    while bin.len() % 4 != 0 { bin.push(0); }
    bvs.push(format!(r#"{{"buffer":0,"byteOffset":{j_off},"byteLength":{j_len},"target":34962}}"#));
    accs.push(format!(r#"{{"bufferView":2,"componentType":5123,"count":{nv},"type":"VEC4"}}"#));

    // 3. WEIGHTS_0 (FLOAT VEC4)
    let w_off = bin.len() as u32;
    for (_, ws) in &w_start_vals {
        for &w in ws { bin.extend_from_slice(&w.to_le_bytes()); }
    }
    let w_len = bin.len() as u32 - w_off;
    bvs.push(format!(r#"{{"buffer":0,"byteOffset":{w_off},"byteLength":{w_len},"target":34962}}"#));
    accs.push(format!(r#"{{"bufferView":3,"componentType":5126,"count":{nv},"type":"VEC4"}}"#));

    // 4. INDICES
    let idx_off = bin.len() as u32;
    for &[a, b, c] in &tri.triangles {
        bin.extend_from_slice(&a.to_le_bytes());
        bin.extend_from_slice(&b.to_le_bytes());
        bin.extend_from_slice(&c.to_le_bytes());
    }
    let idx_len = bin.len() as u32 - idx_off;
    bvs.push(format!(r#"{{"buffer":0,"byteOffset":{idx_off},"byteLength":{idx_len},"target":34963}}"#));
    accs.push(format!(r#"{{"bufferView":4,"componentType":5125,"count":{},"type":"SCALAR"}}"#, tri.triangles.len() * 3));

    // 5. inverseBindMatrices (column-major 4x4 float per bone translating by -head)
    let ibm_off = bin.len() as u32;
    for b in &item.armature.bones {
        let m: [f32; 16] = [
            1.0, 0.0, 0.0, 0.0,
            0.0, 1.0, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            -b.head_rest[0] as f32, -b.head_rest[1] as f32, -b.head_rest[2] as f32, 1.0,
        ];
        for v in m { bin.extend_from_slice(&v.to_le_bytes()); }
    }
    let ibm_len = bin.len() as u32 - ibm_off;
    bvs.push(format!(r#"{{"buffer":0,"byteOffset":{ibm_off},"byteLength":{ibm_len}}}"#));
    accs.push(format!(r#"{{"bufferView":5,"componentType":5126,"count":{nb},"type":"MAT4"}}"#));

    // Build nodes: node 0 = skinned mesh, nodes 1..=nb = bones
    let mut nodes = Vec::<String>::new();
    let mesh_name = item.name.replace('"', "");
    nodes.push(format!(r#"{{"name":"{mesh_name}","mesh":0,"skin":0}}"#));
    let mut bone_children: Vec<Vec<usize>> = vec![Vec::new(); nb];
    let mut root_bones = Vec::<usize>::new();
    for (bi, b) in item.armature.bones.iter().enumerate() {
        if let Some(ref pname) = b.parent {
            if let Some(pi) = item.armature.bones.iter().position(|x| &x.name == pname) {
                bone_children[pi].push(1 + bi);
                continue;
            }
        }
        root_bones.push(1 + bi);
    }
    for (bi, b) in item.armature.bones.iter().enumerate() {
        let parent_head = b.parent.as_deref()
            .and_then(|pn| item.armature.bones.iter().find(|x| x.name == pn))
            .map(|p| p.head_rest)
            .unwrap_or([0.0; 3]);
        let rel = [
            (b.head_rest[0] - parent_head[0]) as f32,
            (b.head_rest[1] - parent_head[1]) as f32,
            (b.head_rest[2] - parent_head[2]) as f32,
        ];
        let ch = if bone_children[bi].is_empty() {
            String::new()
        } else {
            format!(r#","children":[{}]"#, bone_children[bi].iter().map(|i| i.to_string()).collect::<Vec<_>>().join(","))
        };
        nodes.push(format!(
            r#"{{"name":"{}","translation":[{},{},{}]{ch}}}"#,
            b.name.replace('"', ""), rel[0], rel[1], rel[2]
        ));
    }
    let joint_indices: Vec<String> = (1..=nb).map(|i| i.to_string()).collect();
    let mut scene_nodes = vec!["0".to_string()];
    for r in root_bones { scene_nodes.push(r.to_string()); }

    // Optional bone rotation animation sampler (first animated bone)
    let anim_json = if item.bone_rot_keys.len() >= 2 {
        let target_bi = item.bone_rot_keys[0].1.min(nb.saturating_sub(1));
        let t_off = bin.len() as u32;
        let mut t_min = f32::INFINITY;
        let mut t_max = f32::NEG_INFINITY;
        for &(t, _, _) in item.bone_rot_keys {
            t_min = t_min.min(t);
            t_max = t_max.max(t);
            bin.extend_from_slice(&t.to_le_bytes());
        }
        let t_len = bin.len() as u32 - t_off;
        let r_off = bin.len() as u32;
        for &(_, _, q) in item.bone_rot_keys {
            for c in q { bin.extend_from_slice(&c.to_le_bytes()); }
        }
        let r_len = bin.len() as u32 - r_off;
        let bv_t = bvs.len();
        bvs.push(format!(r#"{{"buffer":0,"byteOffset":{t_off},"byteLength":{t_len}}}"#));
        bvs.push(format!(r#"{{"buffer":0,"byteOffset":{r_off},"byteLength":{r_len}}}"#));
        let acc_t = accs.len();
        accs.push(format!(r#"{{"bufferView":{bv_t},"componentType":5126,"count":{},"type":"SCALAR","min":[{t_min}],"max":[{t_max}]}}"#, item.bone_rot_keys.len()));
        accs.push(format!(r#"{{"bufferView":{},"componentType":5126,"count":{},"type":"VEC4"}}"#, bv_t + 1, item.bone_rot_keys.len()));
        format!(
            r#","animations":[{{"name":"AetherRigAnim","samplers":[{{"input":{acc_t},"interpolation":"LINEAR","output":{}}}],"channels":[{{"sampler":0,"target":{{"node":{},"path":"rotation"}}}}]}}]"#,
            acc_t + 1, 1 + target_bi
        )
    } else {
        String::new()
    };

    let json = format!(
        r#"{{"asset":{{"version":"2.0","generator":"AETHER aether_io Skin+Anim"}},"scene":0,"scenes":[{{"nodes":[{}]}}],"nodes":[{}],"skins":[{{"inverseBindMatrices":5,"joints":[{}]}}],"meshes":[{{"name":"{mesh_name}","primitives":[{{"attributes":{{"POSITION":0,"NORMAL":1,"JOINTS_0":2,"WEIGHTS_0":3}},"indices":4}}]}}],"buffers":[{{"byteLength":{}}}],"bufferViews":[{}],"accessors":[{}]{anim_json}}}"#,
        scene_nodes.join(","), nodes.join(","), joint_indices.join(","), bin.len(), bvs.join(","), accs.join(",")
    );
    let mut jbytes = json.into_bytes();
    while jbytes.len() % 4 != 0 { jbytes.push(b' '); }
    let total_len = 12 + 8 + jbytes.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    glb.extend_from_slice(&(jbytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"JSON");
    glb.extend_from_slice(&jbytes);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"BIN\0");
    glb.extend_from_slice(&bin);
    glb
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_rigging::Bone;

    #[test]
    fn skinned_glb_contains_skins_weights_and_bone_anim() {
        let cyl = Mesh::create_cylinder("ArmMesh", 0.3, 2.0, 8);
        let mut arm = Armature::new("ArmRig");
        arm.add_bone(Bone::new("Root", None, [0.0, 0.0, -1.0], [0.0, 0.0, 0.0]));
        arm.add_bone(Bone::new("Upper", Some("Root".into()), [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]));
        let w = arm.auto_weights(&cyl);
        let rkeys = [
            (0.0_f32, 1usize, [0.0, 0.0, 0.0, 1.0]),
            (1.0, 1, [0.0, 0.0, std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2]),
        ];
        let glb = export_skinned_glb(&GlbSkinItem {
            name: "RiggedArm",
            mesh: &cyl,
            armature: &arm,
            weights: &w,
            bone_rot_keys: &rkeys,
        });
        assert_eq!(&glb[0..4], b"glTF");
        assert_eq!(u32::from_le_bytes([glb[4], glb[5], glb[6], glb[7]]), 2);
        let jlen = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
        assert_eq!(&glb[16..20], b"JSON");
        let jtxt = std::str::from_utf8(&glb[20..20 + jlen]).unwrap();
        assert!(jtxt.contains("\"skins\""));
        assert!(jtxt.contains("\"JOINTS_0\""));
        assert!(jtxt.contains("\"WEIGHTS_0\""));
        assert!(jtxt.contains("AetherRigAnim"));
        assert!(jtxt.contains("\"rotation\""));
    }

    #[test]
    fn morph_glb_contains_targets_weights_and_names() {
        let mut cube = Mesh::create_box("MorphCube", [2.0, 2.0, 2.0]);
        let mut offsets = vec![[0.0f64; 3]; cube.vertices.len()];
        for (i, v) in cube.vertices.iter().enumerate() {
            if v[2] > 0.0 { offsets[i] = [0.0, 0.0, 0.75]; }
        }
        cube.shape_keys.push(aether_geometry::ShapeKey { name: "StretchZ".into(), value: 0.5, offsets });
        let glb = export_morph_glb("MorphCube", &cube);
        assert_eq!(&glb[0..4], b"glTF");
        let jlen = u32::from_le_bytes([glb[12], glb[13], glb[14], glb[15]]) as usize;
        let jtxt = std::str::from_utf8(&glb[20..20 + jlen]).unwrap();
        assert!(jtxt.contains("\"targets\""));
        assert!(jtxt.contains("StretchZ"));
        assert!(jtxt.contains("\"weights\":[0.5]"));
    }
}

/// Export a mesh with all its `ShapeKey` morph targets to binary glTF 2.0 (`.glb`),
/// preserving exact target names (`extras.targetNames`), default weights, and `POSITION` deltas.
pub fn export_morph_glb(name: &str, mesh: &Mesh) -> Vec<u8> {
    let tri = mesh.triangulate();
    let nv = mesh.vertices.len();
    let mut bin = Vec::<u8>::new();
    let mut bvs = Vec::<String>::new();
    let mut accs = Vec::<String>::new();

    // 0. Base POSITION
    let pos_off = bin.len() as u32;
    let mut min_p = [f32::INFINITY; 3];
    let mut max_p = [f32::NEG_INFINITY; 3];
    for &v in &mesh.vertices {
        for k in 0..3 {
            let fv = v[k] as f32;
            min_p[k] = min_p[k].min(fv);
            max_p[k] = max_p[k].max(fv);
            bin.extend_from_slice(&fv.to_le_bytes());
        }
    }
    bvs.push(format!(r#"{{"buffer":0,"byteOffset":{pos_off},"byteLength":{},"target":34962}}"#, bin.len() as u32 - pos_off));
    accs.push(format!(r#"{{"bufferView":0,"componentType":5126,"count":{nv},"type":"VEC3","min":[{},{},{}],"max":[{},{},{}]}}"#,
        min_p[0], min_p[1], min_p[2], max_p[0], max_p[1], max_p[2]));

    // 1. INDICES
    let idx_off = bin.len() as u32;
    for &[a, b, c] in &tri.triangles {
        bin.extend_from_slice(&a.to_le_bytes());
        bin.extend_from_slice(&b.to_le_bytes());
        bin.extend_from_slice(&c.to_le_bytes());
    }
    bvs.push(format!(r#"{{"buffer":0,"byteOffset":{idx_off},"byteLength":{},"target":34963}}"#, bin.len() as u32 - idx_off));
    accs.push(format!(r#"{{"bufferView":1,"componentType":5125,"count":{},"type":"SCALAR"}}"#, tri.triangles.len() * 3));

    // 2+. Morph targets (`POSITION` deltas)
    let mut targets_json = Vec::<String>::new();
    let mut weights_json = Vec::<String>::new();
    let mut names_json = Vec::<String>::new();
    for sk in &mesh.shape_keys {
        let off = bin.len() as u32;
        let mut tmin = [f32::INFINITY; 3];
        let mut tmax = [f32::NEG_INFINITY; 3];
        for i in 0..nv {
            let d = sk.offsets.get(i).copied().unwrap_or([0.0; 3]);
            for k in 0..3 {
                let fd = d[k] as f32;
                tmin[k] = tmin[k].min(fd);
                tmax[k] = tmax[k].max(fd);
                bin.extend_from_slice(&fd.to_le_bytes());
            }
        }
        let bvi = bvs.len();
        let ai = accs.len();
        bvs.push(format!(r#"{{"buffer":0,"byteOffset":{off},"byteLength":{},"target":34962}}"#, bin.len() as u32 - off));
        accs.push(format!(r#"{{"bufferView":{bvi},"componentType":5126,"count":{nv},"type":"VEC3","min":[{},{},{}],"max":[{},{},{}]}}"#,
            tmin[0], tmin[1], tmin[2], tmax[0], tmax[1], tmax[2]));
        targets_json.push(format!(r#"{{"POSITION":{ai}}}"#));
        weights_json.push(format!("{}", sk.value));
        names_json.push(format!(r#""{}""#, sk.name.replace('"', "")));
    }

    let clean_name = name.replace('"', "");
    let morph_part = if targets_json.is_empty() {
        String::new()
    } else {
        format!(r#","targets":[{}]"#, targets_json.join(","))
    };
    let weights_part = if weights_json.is_empty() {
        String::new()
    } else {
        format!(r#","weights":[{}],"extras":{{"targetNames":[{}]}}"#, weights_json.join(","), names_json.join(","))
    };
    let json = format!(
        r#"{{"asset":{{"version":"2.0","generator":"AETHER aether_io MorphTargets"}},"scene":0,"scenes":[{{"nodes":[0]}}],"nodes":[{{"name":"{clean_name}","mesh":0}}],"meshes":[{{"name":"{clean_name}","primitives":[{{"attributes":{{"POSITION":0}},"indices":1{morph_part}}}]{weights_part}}}],"buffers":[{{"byteLength":{}}}],"bufferViews":[{}],"accessors":[{}]}}"#,
        bin.len(), bvs.join(","), accs.join(",")
    );
    let mut jbytes = json.into_bytes();
    while jbytes.len() % 4 != 0 { jbytes.push(b' '); }
    let total_len = 12 + 8 + jbytes.len() + 8 + bin.len();
    let mut glb = Vec::with_capacity(total_len);
    glb.extend_from_slice(b"glTF");
    glb.extend_from_slice(&2u32.to_le_bytes());
    glb.extend_from_slice(&(total_len as u32).to_le_bytes());
    glb.extend_from_slice(&(jbytes.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"JSON");
    glb.extend_from_slice(&jbytes);
    glb.extend_from_slice(&(bin.len() as u32).to_le_bytes());
    glb.extend_from_slice(b"BIN\0");
    glb.extend_from_slice(&bin);
    glb
}
