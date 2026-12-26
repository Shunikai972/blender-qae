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

/// Optional glTF 2.0 KHR material, texture-transform, and punctual-light extension payload.
#[derive(Debug, Clone)]
pub struct GlbExtMaterial<'a> {
    pub name: &'a str,
    pub mesh: &'a Mesh,
    pub base_color: [f32; 4],
    pub metallic: f32,
    pub roughness: f32,
    pub emissive_factor: [f32; 3],
    pub emissive_strength: f32,
    pub clearcoat_factor: f32,
    pub clearcoat_roughness_factor: f32,
    pub transmission_factor: f32,
    pub ior: f32,
    pub tex_rgba: Option<(u32, u32, &'a [u8])>,
    pub tex_offset: [f32; 2],
    pub tex_rotation: f32,
    pub tex_scale: [f32; 2],
}

#[derive(Debug, Clone)]
pub struct GlbExtLight<'a> {
    pub name: &'a str,
    /// `"point"`, `"spot"`, or `"directional"`.
    pub kind: &'a str,
    pub color: [f32; 3],
    pub intensity: f32,
    pub translation: [f32; 3],
    pub inner_cone_angle: f32,
    pub outer_cone_angle: f32,
}

/// Export a `.glb` 2.0 scene with `KHR_materials_emissive_strength`, `KHR_materials_clearcoat`,
/// `KHR_materials_transmission`, `KHR_materials_ior`, `KHR_texture_transform`, and `KHR_lights_punctual`.
pub fn export_scene_glb_extensions(items: &[GlbExtMaterial<'_>], lights: &[GlbExtLight<'_>]) -> Vec<u8> {
    let mut bin = Vec::<u8>::new();
    let mut bvs = Vec::<String>::new();
    let mut accs = Vec::<String>::new();
    let mut mats = Vec::<String>::new();
    let mut mesh_defs = Vec::<String>::new();
    let mut node_defs = Vec::<String>::new();
    let mut scene_nodes = Vec::<String>::new();
    let mut images = Vec::<String>::new();
    let mut textures = Vec::<String>::new();
    let mut used = std::collections::BTreeSet::<&'static str>::new();

    for (idx, it) in items.iter().enumerate() {
        let name = it.name.replace('"', "");
        let tri = it.mesh.triangulate();
        let nv = it.mesh.vertices.len();

        let pos_off = bin.len() as u32;
        let mut min_p = [f32::INFINITY; 3];
        let mut max_p = [f32::NEG_INFINITY; 3];
        for &v in &it.mesh.vertices {
            for k in 0..3 {
                let fv = v[k] as f32;
                min_p[k] = min_p[k].min(fv);
                max_p[k] = max_p[k].max(fv);
                bin.extend_from_slice(&fv.to_le_bytes());
            }
        }
        let pos_len = bin.len() as u32 - pos_off;

        let nrm_off = bin.len() as u32;
        for i in 0..nv {
            let n = it.mesh.vertex_normals.get(i).copied().unwrap_or([0.0, 0.0, 1.0]);
            for c in n { bin.extend_from_slice(&(c as f32).to_le_bytes()); }
        }
        let nrm_len = bin.len() as u32 - nrm_off;

        let uv_off = bin.len() as u32;
        let b = it.mesh.bounds();
        let sx = (b.max.x - b.min.x).max(1e-6);
        let sy = (b.max.y - b.min.y).max(1e-6);
        for &v in &it.mesh.vertices {
            bin.extend_from_slice(&(((v[0] - b.min.x) / sx) as f32).to_le_bytes());
            bin.extend_from_slice(&(((v[1] - b.min.y) / sy) as f32).to_le_bytes());
        }
        let uv_len = bin.len() as u32 - uv_off;

        let idx_off = bin.len() as u32;
        for &[a, bb, c] in &tri.triangles {
            bin.extend_from_slice(&a.to_le_bytes());
            bin.extend_from_slice(&bb.to_le_bytes());
            bin.extend_from_slice(&c.to_le_bytes());
        }
        let idx_len = bin.len() as u32 - idx_off;
        while bin.len() % 4 != 0 { bin.push(0); }

        let bv0 = bvs.len();
        bvs.push(format!(r#"{{"buffer":0,"byteOffset":{pos_off},"byteLength":{pos_len},"target":34962}}"#));
        bvs.push(format!(r#"{{"buffer":0,"byteOffset":{nrm_off},"byteLength":{nrm_len},"target":34962}}"#));
        bvs.push(format!(r#"{{"buffer":0,"byteOffset":{uv_off},"byteLength":{uv_len},"target":34962}}"#));
        bvs.push(format!(r#"{{"buffer":0,"byteOffset":{idx_off},"byteLength":{idx_len},"target":34963}}"#));

        let a0 = accs.len();
        accs.push(format!(r#"{{"bufferView":{bv0},"componentType":5126,"count":{nv},"type":"VEC3","min":[{},{},{}],"max":[{},{},{}]}}"#,
            min_p[0], min_p[1], min_p[2], max_p[0], max_p[1], max_p[2]));
        accs.push(format!(r#"{{"bufferView":{},"componentType":5126,"count":{nv},"type":"VEC3"}}"#, bv0 + 1));
        accs.push(format!(r#"{{"bufferView":{},"componentType":5126,"count":{nv},"type":"VEC2"}}"#, bv0 + 2));
        accs.push(format!(r#"{{"bufferView":{},"componentType":5125,"count":{},"type":"SCALAR"}}"#, bv0 + 3, tri.triangles.len() * 3));

        let mut tex_json = String::new();
        if let Some((w, h, rgba)) = it.tex_rgba {
            let png = crate::gltf_tex::encode_png_rgba8(w, h, rgba);
            let po = bin.len() as u32;
            bin.extend_from_slice(&png);
            let pl = png.len() as u32;
            while bin.len() % 4 != 0 { bin.push(0); }
            let bv_img = bvs.len();
            bvs.push(format!(r#"{{"buffer":0,"byteOffset":{po},"byteLength":{pl}}}"#));
            let img_i = images.len();
            images.push(format!(r#"{{"bufferView":{bv_img},"mimeType":"image/png"}}"#));
            let tex_i = textures.len();
            textures.push(format!(r#"{{"source":{img_i}}}"#));
            used.insert("KHR_texture_transform");
            tex_json = format!(
                r#","baseColorTexture":{{"index":{tex_i},"extensions":{{"KHR_texture_transform":{{"offset":[{},{}],"rotation":{},"scale":[{},{}]}}}}}}"#,
                it.tex_offset[0], it.tex_offset[1], it.tex_rotation, it.tex_scale[0], it.tex_scale[1]
            );
        }

        let mut mat_exts = Vec::<String>::new();
        if (it.emissive_strength - 1.0).abs() > 1e-6 {
            used.insert("KHR_materials_emissive_strength");
            mat_exts.push(format!(r#""KHR_materials_emissive_strength":{{"emissiveStrength":{}}}"#, it.emissive_strength));
        }
        if it.clearcoat_factor > 0.0 || it.clearcoat_roughness_factor > 0.0 {
            used.insert("KHR_materials_clearcoat");
            mat_exts.push(format!(r#""KHR_materials_clearcoat":{{"clearcoatFactor":{},"clearcoatRoughnessFactor":{}}}"#, it.clearcoat_factor, it.clearcoat_roughness_factor));
        }
        if it.transmission_factor > 0.0 {
            used.insert("KHR_materials_transmission");
            mat_exts.push(format!(r#""KHR_materials_transmission":{{"transmissionFactor":{}}}"#, it.transmission_factor));
        }
        if (it.ior - 1.5).abs() > 1e-6 {
            used.insert("KHR_materials_ior");
            mat_exts.push(format!(r#""KHR_materials_ior":{{"ior":{}}}"#, it.ior));
        }
        let ext_part = if mat_exts.is_empty() { String::new() } else { format!(r#","extensions":{{{}}}"#, mat_exts.join(",")) };
        mats.push(format!(
            r#"{{"name":"{name}_Mat","emissiveFactor":[{},{},{}],"pbrMetallicRoughness":{{"baseColorFactor":[{},{},{},{}],"metallicFactor":{},"roughnessFactor":{}{tex_json}}}{ext_part}}}"#,
            it.emissive_factor[0], it.emissive_factor[1], it.emissive_factor[2],
            it.base_color[0], it.base_color[1], it.base_color[2], it.base_color[3],
            it.metallic, it.roughness
        ));
        mesh_defs.push(format!(
            r#"{{"name":"{name}","primitives":[{{"attributes":{{"POSITION":{a0},"NORMAL":{},"TEXCOORD_0":{}}},"indices":{},"material":{idx}}}]}}"#,
            a0 + 1, a0 + 2, a0 + 3
        ));
        scene_nodes.push(node_defs.len().to_string());
        node_defs.push(format!(r#"{{"name":"{name}","mesh":{idx}}}"#));
    }

    let mut light_defs = Vec::<String>::new();
    if !lights.is_empty() {
        used.insert("KHR_lights_punctual");
        for (li, l) in lights.iter().enumerate() {
            let lname = l.name.replace('"', "");
            let spot_part = if l.kind == "spot" {
                format!(r#","spot":{{"innerConeAngle":{},"outerConeAngle":{}}}"#, l.inner_cone_angle, l.outer_cone_angle)
            } else {
                String::new()
            };
            light_defs.push(format!(
                r#"{{"name":"{lname}","type":"{}","color":[{},{},{}],"intensity":{}{spot_part}}}"#,
                l.kind, l.color[0], l.color[1], l.color[2], l.intensity
            ));
            scene_nodes.push(node_defs.len().to_string());
            node_defs.push(format!(
                r#"{{"name":"{lname}","translation":[{},{},{}],"extensions":{{"KHR_lights_punctual":{{"light":{li}}}}}}}"#,
                l.translation[0], l.translation[1], l.translation[2]
            ));
        }
    }

    let ext_used_json = if used.is_empty() {
        String::new()
    } else {
        let list: Vec<String> = used.iter().map(|s| format!(r#""{s}""#)).collect();
        format!(r#","extensionsUsed":[{}]"#, list.join(","))
    };
    let top_ext_json = if light_defs.is_empty() {
        String::new()
    } else {
        format!(r#","extensions":{{"KHR_lights_punctual":{{"lights":[{}]}}}}"#, light_defs.join(","))
    };
    let tex_top = if images.is_empty() {
        String::new()
    } else {
        format!(r#","images":[{}],"textures":[{}]"#, images.join(","), textures.join(","))
    };
    let json = format!(
        r#"{{"asset":{{"version":"2.0","generator":"AETHER aether_io Extensions"}},"scene":0,"scenes":[{{"nodes":[{}]}}],"nodes":[{}],"meshes":[{}],"materials":[{}]{tex_top},"buffers":[{{"byteLength":{}}}],"bufferViews":[{}],"accessors":[{}]{ext_used_json}{top_ext_json}}}"#,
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
