//! Wave 247: Simultaneous single-dispatch multi-feature Cycles GPU integration suite
//! combining ALL on-demand W239-W246 modules in ONE AMDVLK Vulkan compute pipeline:
//!   Panel 0: Nishita MS sun-guided lit diffuse ground + `RadialTiling` (5.4 sides, roundness=0.4)
//!   Panel 1: Exact Cycles `Bump` (`Strength=0.3, Distance=2.0, Invert=1`) on `BsdfDiffuse`
//!   Panel 2: Stratified `BevelNormal` (`radius=0.3`) on cube edge (local BVH ignores neighbors!)
//!   Panel 3: `NormalMap` (`TANGENT`) on UV-mapped quad + `BsdfDiffuse`
//!   Panel 4: `VectorTransform` (`WORLD -> CAMERA`, `POINT`) emitting shifted color
//!   Panel 5: Pure-Rust LM-63 `TexIes` photometric emitter packed inside `@binding(5) tex_rgba`

use aether_geometry::{Face, Mesh, UvLayer};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    bake_nishita_sun_light, render_gpu_shader_trees_hdr_env, GpuEnvMap, GpuPathTraceConfig,
    GpuPathTraceObject, GpuTexture,
};
use aether_render::ies::IesProfile;
use aether_render::sky_nishita::{NishitaMode, NishitaParams, NishitaSkyState};
use std::time::Instant;

fn quad_uv(name: &str, cx: f64) -> Mesh {
    let mut m = Mesh::new(
        name,
        vec![[cx - 1.0, -2.0, 0.0], [cx + 1.0, -2.0, 0.0], [cx + 1.0, 2.0, 0.0], [cx - 1.0, 2.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    m.uv_layers.push(UvLayer {
        name: "UVMap".into(),
        face_corner_uvs: vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]],
    });
    m
}

fn cube_at(name: &str, cx: f64) -> Mesh {
    let mut m = Mesh::create_box(name, [2.0, 2.0, 2.0]);
    for v in &mut m.vertices {
        v[0] += cx;
        v[2] -= 1.0; // top face sits cleanly at z = 0.0
    }
    m.recompute_normals();
    m
}

fn emit_shifted(mut nodes: Vec<ShaderNode>, mut links: Vec<ShaderLink>, out_node: &str, off: f32) -> ShaderNodeTree {
    nodes.push(ShaderNode { id: "off".into(), kind: K::RgbConstant { rgb: [off; 3] } });
    nodes.push(ShaderNode { id: "bt".into(), kind: K::ValueFloat { value: 7.0 } });
    nodes.push(ShaderNode { id: "clm".into(), kind: K::ValueFloat { value: 0.0 } });
    nodes.push(ShaderNode { id: "sh".into(), kind: K::MixColor { factor: 1.0, a: [0.0; 3], b: [off; 3] } });
    nodes.push(ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } });
    links.push(ShaderLink { from: out_node.into(), to: "sh".into(), to_socket: "A".into() });
    links.push(ShaderLink { from: "off".into(), to: "sh".into(), to_socket: "B".into() });
    links.push(ShaderLink { from: "bt".into(), to: "sh".into(), to_socket: "Blend Type".into() });
    links.push(ShaderLink { from: "clm".into(), to: "sh".into(), to_socket: "Clamp Result".into() });
    links.push(ShaderLink { from: "sh".into(), to: "em".into(), to_socket: "Color".into() });
    ShaderNodeTree { nodes, links, output_node: Some("em".into()), ..Default::default() }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        return Err("Usage: wave247_cycles_hero_suite <profile.ies> <out.json>".into());
    }
    let ies_txt = std::fs::read_to_string(&args[1]).map_err(|e| e.to_string())?;
    let prof = IesProfile::parse(&ies_txt)?;
    let (pw, ph, pbytes) = prof.pack_as_rgba8_bytes();
    let ies_tex = GpuTexture { width: pw, height: ph, rgba8: &pbytes };

    let sky = NishitaSkyState::new(NishitaParams {
        mode: NishitaMode::MultipleScattering,
        sun_disc: true,
        sun_size: 2.5f32.to_radians(),
        sun_intensity: 0.5,
        sun_elevation: 35.0f32.to_radians(),
        sun_rotation: 20.0f32.to_radians(),
        altitude: 200.0,
        air_density: 1.0,
        aerosol_density: 1.2,
        ozone_density: 1.0,
    });
    let dome_rgb = sky.bake_equirect_no_disc(128, 64);
    let dome_env = GpuEnvMap { width: 128, height: 64, rgb: &dome_rgb, strength: 1.0 };
    let lights = [bake_nishita_sun_light(&sky)];

    // 6 non-overlapping objects side by side at x = 0, 4, 8, 12, 16, 20 (spaced so BevelNormal & AO ignore neighbors)
    let m0 = quad_uv("p_rt", 0.0);
    let m1 = quad_uv("p_bump", 4.0);
    let m2 = cube_at("p_bev", 8.0);
    let m3 = quad_uv("p_nm", 12.0);
    let m4 = quad_uv("p_vt", 16.0);
    let m5 = quad_uv("p_ies", 20.0);
    let objs = [
        GpuPathTraceObject { mesh: &m0, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
        GpuPathTraceObject { mesh: &m1, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
        GpuPathTraceObject { mesh: &m2, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
        GpuPathTraceObject { mesh: &m3, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
        GpuPathTraceObject { mesh: &m4, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
        GpuPathTraceObject { mesh: &m5, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
    ];
    let trees = [
        // Panel 0: RadialTiling (5.4 sides, roundness=0.4, normalized) -> BsdfDiffuse lit by Nishita sun-guided sky
        ShaderNodeTree {
            nodes: vec![
                ShaderNode { id: "v".into(), kind: K::CombineXyz { x: 0.5, y: 0.6, z: 0.0 } },
                ShaderNode { id: "r".into(), kind: K::ValueFloat { value: 0.4 } },
                ShaderNode { id: "nr".into(), kind: K::ValueFloat { value: 1.0 } },
                ShaderNode { id: "om".into(), kind: K::ValueFloat { value: 0.0 } },
                ShaderNode { id: "rt".into(), kind: K::RadialTiling { sides: 5.4 } },
                ShaderNode { id: "d".into(), kind: K::BsdfDiffuse { roughness: 0.0 } },
            ],
            links: vec![
                ShaderLink { from: "v".into(), to: "rt".into(), to_socket: "Vector".into() },
                ShaderLink { from: "r".into(), to: "rt".into(), to_socket: "Roundness".into() },
                ShaderLink { from: "nr".into(), to: "rt".into(), to_socket: "Normalize".into() },
                ShaderLink { from: "om".into(), to: "rt".into(), to_socket: "Output Mode".into() },
                ShaderLink { from: "rt".into(), to: "d".into(), to_socket: "Color".into() },
            ],
            output_node: Some("d".into()),
            ..Default::default()
        },
        // Panel 1: Exact Cycles Bump (`sin(2*x)`, str=0.3, dist=2.0, invert=1) -> BsdfDiffuse lit by Nishita sun-guided sky
        ShaderNodeTree {
            nodes: vec![
                ShaderNode { id: "tc".into(), kind: K::TexCoordObject },
                ShaderNode { id: "sx".into(), kind: K::SeparateXyz { axis: 0 } },
                ShaderNode { id: "ml".into(), kind: K::MathMultiply { constant: 2.0 } },
                ShaderNode { id: "sn".into(), kind: K::MathSine },
                ShaderNode { id: "st".into(), kind: K::ValueFloat { value: 0.3 } },
                ShaderNode { id: "ds".into(), kind: K::ValueFloat { value: 2.0 } },
                ShaderNode { id: "iv".into(), kind: K::ValueFloat { value: 1.0 } },
                ShaderNode { id: "bm".into(), kind: K::Bump { strength: 0.3 } },
                ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.7, 0.75, 0.8] } },
                ShaderNode { id: "d".into(), kind: K::BsdfDiffuse { roughness: 0.0 } },
            ],
            links: vec![
                ShaderLink { from: "tc".into(), to: "sx".into(), to_socket: "Vector".into() },
                ShaderLink { from: "sx".into(), to: "ml".into(), to_socket: "Value".into() },
                ShaderLink { from: "ml".into(), to: "sn".into(), to_socket: "Value".into() },
                ShaderLink { from: "sn".into(), to: "bm".into(), to_socket: "Height".into() },
                ShaderLink { from: "st".into(), to: "bm".into(), to_socket: "Strength".into() },
                ShaderLink { from: "ds".into(), to: "bm".into(), to_socket: "Distance".into() },
                ShaderLink { from: "iv".into(), to: "bm".into(), to_socket: "Invert".into() },
                ShaderLink { from: "c".into(), to: "d".into(), to_socket: "Color".into() },
                ShaderLink { from: "bm".into(), to: "d".into(), to_socket: "Normal".into() },
            ],
            output_node: Some("d".into()),
            ..Default::default()
        },
        // Panel 2: Stratified BevelNormal (radius=0.3, samples=16) on cube top edge
        emit_shifted(
            vec![
                ShaderNode { id: "s".into(), kind: K::ValueFloat { value: 16.0 } },
                ShaderNode { id: "bv".into(), kind: K::BevelNormal { radius: 0.3 } },
            ],
            vec![ShaderLink { from: "s".into(), to: "bv".into(), to_socket: "Samples".into() }],
            "bv",
            4.0,
        ),
        // Panel 3: NormalMap (TANGENT, str=1.2) emitted directly
        emit_shifted(
            vec![
                ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.3, 0.7, 0.85] } },
                ShaderNode { id: "s".into(), kind: K::ValueFloat { value: 1.2 } },
                ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: 0.0 } },
                ShaderNode { id: "n".into(), kind: K::NormalMap { strength: 1.2 } },
            ],
            vec![
                ShaderLink { from: "c".into(), to: "n".into(), to_socket: "Color".into() },
                ShaderLink { from: "s".into(), to: "n".into(), to_socket: "Strength".into() },
                ShaderLink { from: "sp".into(), to: "n".into(), to_socket: "Space".into() },
            ],
            "n",
            4.0,
        ),
        // Panel 4: VectorTransform (WORLD -> CAMERA, POINT)
        emit_shifted(
            vec![
                ShaderNode { id: "v".into(), kind: K::CombineXyz { x: 1.0, y: -0.5, z: 2.0 } },
                ShaderNode { id: "t".into(), kind: K::ValueFloat { value: 0.0 } },
                ShaderNode { id: "f".into(), kind: K::ValueFloat { value: 0.0 } },
                ShaderNode { id: "o".into(), kind: K::ValueFloat { value: 2.0 } },
                ShaderNode { id: "vt".into(), kind: K::VectorTransform },
            ],
            vec![
                ShaderLink { from: "v".into(), to: "vt".into(), to_socket: "Vector".into() },
                ShaderLink { from: "t".into(), to: "vt".into(), to_socket: "Type".into() },
                ShaderLink { from: "f".into(), to: "vt".into(), to_socket: "From".into() },
                ShaderLink { from: "o".into(), to: "vt".into(), to_socket: "To".into() },
            ],
            "vt",
            20.0,
        ),
        // Panel 5: Pure-Rust LM-63 TexIes photometric emitter via @binding(5) tex_rgba
        ShaderNodeTree {
            nodes: vec![
                ShaderNode { id: "v".into(), kind: K::CombineXyz { x: 0.6, y: 0.3, z: -0.74 } },
                ShaderNode { id: "s".into(), kind: K::ValueFloat { value: 2.0 } },
                ShaderNode { id: "ie".into(), kind: K::TexIes { strength: 2.0 } },
                ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
            ],
            links: vec![
                ShaderLink { from: "v".into(), to: "ie".into(), to_socket: "Vector".into() },
                ShaderLink { from: "s".into(), to: "ie".into(), to_socket: "Strength".into() },
                ShaderLink { from: "ie".into(), to: "em".into(), to_socket: "Color".into() },
            ],
            output_node: Some("em".into()),
            ..Default::default()
        },
    ];
    let imgs = [None, None, None, None, None, Some(ies_tex)];

    let targets: [(&str, [f32; 3], [f32; 3], u32, f32); 6] = [
        ("hero_radial_nishita_lit", [0.0, 0.0, 5.0], [0.0, 0.0, 0.0], 64, 0.0),
        ("hero_bump_nishita_lit", [4.35, 0.0, 5.0], [4.35, 0.0, 0.0], 64, 0.0),
        ("hero_bevel_cube_edge", [8.95, 0.0, 5.0], [8.95, 0.0, 0.0], 64, 4.0),
        ("hero_normal_map_tangent", [12.0, 0.0, 5.0], [12.0, 0.0, 0.0], 8, 4.0),
        ("hero_vector_transform_cam", [16.0, 0.0, 5.0], [16.0, 0.0, 0.0], 8, 20.0),
        ("hero_ies_emitter", [20.0, 0.0, 5.0], [20.0, 0.0, 0.0], 8, 0.0),
    ];
    let mut parts = Vec::new();
    for (nm, cp, ct, spp, off) in targets {
        let cfg = GpuPathTraceConfig {
            width: 8, height: 8, samples_per_pixel: spp, max_bounces: 2, seed: 247,
            cam_pos: cp, cam_target: ct, fov_deg: 0.05,
            aperture: 0.0, focus_dist: 5.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
            cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
        };
        let hdr = render_gpu_shader_trees_hdr_env(&objs, &cfg, None, &trees, &imgs, &lights, Some(&dome_env))?;
        let v = hdr.color[4 * 8 + 4];
        parts.push(format!("\"{nm}\":[{},{},{}]", v[0] - off, v[1] - off, v[2] - off));
    }

    // Benchmark simultaneous 6-module shader pipeline at 768x432, 8 SPP
    let bcfg = GpuPathTraceConfig {
        width: 768, height: 432, samples_per_pixel: 8, max_bounces: 2, seed: 247,
        cam_pos: [10.0, -24.0, 14.0], cam_target: [10.0, 0.0, 0.0], fov_deg: 45.0,
        aperture: 0.0, focus_dist: 24.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let t0 = Instant::now();
    let _ = render_gpu_shader_trees_hdr_env(&objs, &bcfg, None, &trees, &imgs, &lights, Some(&dome_env))?;
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    let msps = (768.0 * 432.0 * 8.0) / (ms * 1000.0);
    parts.push(format!("\"bench_ms\":{ms:.2},\"bench_m_samples_per_s\":{msps:.2}"));
    std::fs::write(&args[2], format!("{{{}}}", parts.join(","))).map_err(|e| e.to_string())
}
