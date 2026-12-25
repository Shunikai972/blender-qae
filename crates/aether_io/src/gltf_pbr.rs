//! Pure-Rust binary glTF 2.0 (`.glb`) exporter with **PBR metallic-roughness materials**
//! and **translation keyframe animation channels**, verified directly by Blender 5.2.2 LTS
//! `bpy.ops.import_scene.gltf`.

use aether_geometry::Mesh;

pub struct GlbPbrItem<'a> {
    pub name: &'a str,
    pub mesh: &'a Mesh,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    /// Optional `(time_sec, gltf_y_up_or_raw_xyz)` keyframes on node `translation`.
    pub translation_keys: &'a [(f32, [f32; 3])],
}

/// Export multi-object binary glTF 2.0 (`.glb`) containing PBR materials and animation samplers.
pub fn export_scene_glb_pbr_anim(items: &[GlbPbrItem<'_>]) -> Vec<u8> {
    let mut bin = Vec::<u8>::new();
    let mut bvs = Vec::<String>::new();
    let mut accs = Vec::<String>::new();
    let mut mats = Vec::<String>::new();
    let mut mesh_defs = Vec::<String>::new();
    let mut node_defs = Vec::<String>::new();
    let mut scene_nodes = Vec::<String>::new();
    let mut anim_samplers = Vec::<String>::new();
    let mut anim_channels = Vec::<String>::new();

    for (idx, it) in items.iter().enumerate() {
        let name = it.name.replace('"', "");
        let tri = it.mesh.triangulate();

        let pos_off = bin.len() as u32;
        let mut min_p = [f32::INFINITY; 3];
        let mut max_p = [f32::NEG_INFINITY; 3];
        for &v in &it.mesh.vertices {
            let fv = [v[0] as f32, v[1] as f32, v[2] as f32];
            for k in 0..3 {
                min_p[k] = min_p[k].min(fv[k]);
                max_p[k] = max_p[k].max(fv[k]);
                bin.extend_from_slice(&fv[k].to_le_bytes());
            }
        }
        let pos_len = bin.len() as u32 - pos_off;

        let norm_off = bin.len() as u32;
        for i in 0..it.mesh.vertices.len() {
            let n = it.mesh.vertex_normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]);
            for c in n {
                bin.extend_from_slice(&(c as f32).to_le_bytes());
            }
        }
        let norm_len = bin.len() as u32 - norm_off;

        let idx_off = bin.len() as u32;
        for &[a, b, c] in &tri.triangles {
            bin.extend_from_slice(&a.to_le_bytes());
            bin.extend_from_slice(&b.to_le_bytes());
            bin.extend_from_slice(&c.to_le_bytes());
        }
        let idx_len = bin.len() as u32 - idx_off;
        while bin.len() % 4 != 0 { bin.push(0); }

        let bv_pos = bvs.len();
        bvs.push(format!(r#"{{"buffer":0,"byteOffset":{pos_off},"byteLength":{pos_len},"target":34962}}"#));
        bvs.push(format!(r#"{{"buffer":0,"byteOffset":{norm_off},"byteLength":{norm_len},"target":34962}}"#));
        bvs.push(format!(r#"{{"buffer":0,"byteOffset":{idx_off},"byteLength":{idx_len},"target":34963}}"#));

        let acc_pos = accs.len();
        accs.push(format!(r#"{{"bufferView":{bv_pos},"componentType":5126,"count":{},"type":"VEC3","min":[{},{},{}],"max":[{},{},{}]}}"#,
            it.mesh.vertices.len(), min_p[0], min_p[1], min_p[2], max_p[0], max_p[1], max_p[2]));
        accs.push(format!(r#"{{"bufferView":{},"componentType":5126,"count":{},"type":"VEC3"}}"#,
            bv_pos + 1, it.mesh.vertices.len()));
        accs.push(format!(r#"{{"bufferView":{},"componentType":5125,"count":{},"type":"SCALAR"}}"#,
            bv_pos + 2, tri.triangles.len() * 3));

        mats.push(format!(
            r#"{{"name":"{name}_Mat","pbrMetallicRoughness":{{"baseColorFactor":[{},{},{},{}],"metallicFactor":{},"roughnessFactor":{}}}}}"#,
            it.base_color[0], it.base_color[1], it.base_color[2], it.base_color[3], it.metallic, it.roughness
        ));
        mesh_defs.push(format!(
            r#"{{"name":"{name}","primitives":[{{"attributes":{{"POSITION":{acc_pos},"NORMAL":{}}},"indices":{},"material":{idx}}}]}}"#,
            acc_pos + 1, acc_pos + 2
        ));
        node_defs.push(format!(r#"{{"mesh":{idx},"name":"{name}"}}"#));
        scene_nodes.push(idx.to_string());

        if it.translation_keys.len() >= 2 {
            let t_off = bin.len() as u32;
            let mut t_min = f32::INFINITY;
            let mut t_max = f32::NEG_INFINITY;
            for &(t, _) in it.translation_keys {
                t_min = t_min.min(t);
                t_max = t_max.max(t);
                bin.extend_from_slice(&t.to_le_bytes());
            }
            let t_len = bin.len() as u32 - t_off;

            let v_off = bin.len() as u32;
            for &(_, p) in it.translation_keys {
                for c in p {
                    bin.extend_from_slice(&c.to_le_bytes());
                }
            }
            let v_len = bin.len() as u32 - v_off;
            while bin.len() % 4 != 0 { bin.push(0); }

            let bv_t = bvs.len();
            bvs.push(format!(r#"{{"buffer":0,"byteOffset":{t_off},"byteLength":{t_len}}}"#));
            bvs.push(format!(r#"{{"buffer":0,"byteOffset":{v_off},"byteLength":{v_len}}}"#));
            let acc_t = accs.len();
            accs.push(format!(r#"{{"bufferView":{bv_t},"componentType":5126,"count":{},"type":"SCALAR","min":[{t_min}],"max":[{t_max}]}}"#, it.translation_keys.len()));
            accs.push(format!(r#"{{"bufferView":{},"componentType":5126,"count":{},"type":"VEC3"}}"#, bv_t + 1, it.translation_keys.len()));

            let si = anim_samplers.len();
            anim_samplers.push(format!(r#"{{"input":{acc_t},"interpolation":"LINEAR","output":{}}}"#, acc_t + 1));
            anim_channels.push(format!(r#"{{"sampler":{si},"target":{{"node":{idx},"path":"translation"}}}}"#));
        }
    }

    let anim_json = if anim_channels.is_empty() {
        String::new()
    } else {
        format!(r#","animations":[{{"name":"AetherAnim","samplers":[{}],"channels":[{}]}}]"#,
            anim_samplers.join(","), anim_channels.join(","))
    };

    let json = format!(
        r#"{{"asset":{{"version":"2.0","generator":"AETHER aether_io PBR+Anim"}},"scene":0,"scenes":[{{"nodes":[{}]}}],"nodes":[{}],"meshes":[{}],"materials":[{}],"buffers":[{{"byteLength":{}}}],"bufferViews":[{}],"accessors":[{}]{anim_json}}}"#,
        scene_nodes.join(","), node_defs.join(","), mesh_defs.join(","), mats.join(","), bin.len(), bvs.join(","), accs.join(",")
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
