//! Wave 244 differential harness:
//! - Exact Cycles `Bump` (`svm/displace.h:63-86`: `Strength`, `Distance`, `Invert`, `Normal`)
//! - `AmbientOcclusion` `Only Local` (ignoring neighbor wall!) vs global AO
//! - Exact Cycles `BevelNormal` (`svm/bevel.h:29-325`: cubic BSSRDF sampling on cube edge)

use aether_geometry::{Face, Mesh, UvLayer};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_env, GpuEnvMap, GpuPathTraceConfig, GpuPathTraceObject, GpuTexture,
};

fn emit_shifted(mut nodes: Vec<ShaderNode>, mut links: Vec<ShaderLink>, out_node: &str) -> ShaderNodeTree {
    nodes.push(ShaderNode { id: "off".into(), kind: K::RgbConstant { rgb: [4.0, 4.0, 4.0] } });
    nodes.push(ShaderNode { id: "bt".into(), kind: K::ValueFloat { value: 7.0 } });
    nodes.push(ShaderNode { id: "clm".into(), kind: K::ValueFloat { value: 0.0 } });
    nodes.push(ShaderNode { id: "sh".into(), kind: K::MixColor { factor: 1.0, a: [0.0; 3], b: [4.0; 3] } });
    nodes.push(ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } });
    links.push(ShaderLink { from: out_node.into(), to: "sh".into(), to_socket: "A".into() });
    links.push(ShaderLink { from: "off".into(), to: "sh".into(), to_socket: "B".into() });
    links.push(ShaderLink { from: "bt".into(), to: "sh".into(), to_socket: "Blend Type".into() });
    links.push(ShaderLink { from: "clm".into(), to: "sh".into(), to_socket: "Clamp Result".into() });
    links.push(ShaderLink { from: "sh".into(), to: "em".into(), to_socket: "Color".into() });
    ShaderNodeTree { nodes, links, output_node: Some("em".into()), ..Default::default() }
}

fn quad_uv(name: &str) -> Mesh {
    let mut m = Mesh::new(
        name,
        vec![[-2.0, -2.0, 0.0], [2.0, -2.0, 0.0], [2.0, 2.0, 0.0], [-2.0, 2.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    m.uv_layers.push(UvLayer {
        name: "UVMap".into(),
        face_corner_uvs: vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]],
    });
    m
}

fn bump_tree(strength: f32, dist: f32, inv: f32, noise_scale: f32) -> ShaderNodeTree {
    // Use analytic sine height along world X (`MathSine(SeparateX(TexCoordObject) * scale)`):
    // smooth C∞ height field with exact derivative matching Cycles ray-differential bump.
    emit_shifted(
        vec![
            ShaderNode { id: "tc".into(), kind: K::TexCoordObject },
            ShaderNode { id: "sx".into(), kind: K::SeparateXyz { axis: 0 } },
            ShaderNode { id: "mul".into(), kind: K::MathMultiply { constant: noise_scale } },
            ShaderNode { id: "sn".into(), kind: K::MathSine },
            ShaderNode { id: "st".into(), kind: K::ValueFloat { value: strength } },
            ShaderNode { id: "ds".into(), kind: K::ValueFloat { value: dist } },
            ShaderNode { id: "iv".into(), kind: K::ValueFloat { value: inv } },
            ShaderNode { id: "bm".into(), kind: K::Bump { strength } },
        ],
        vec![
            ShaderLink { from: "tc".into(), to: "sx".into(), to_socket: "Vector".into() },
            ShaderLink { from: "sx".into(), to: "mul".into(), to_socket: "Value".into() },
            ShaderLink { from: "mul".into(), to: "sn".into(), to_socket: "Value".into() },
            ShaderLink { from: "sn".into(), to: "bm".into(), to_socket: "Height".into() },
            ShaderLink { from: "st".into(), to: "bm".into(), to_socket: "Strength".into() },
            ShaderLink { from: "ds".into(), to: "bm".into(), to_socket: "Distance".into() },
            ShaderLink { from: "iv".into(), to: "bm".into(), to_socket: "Invert".into() },
        ],
        "bm",
    )
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave244_bump_ao_bevel <out.json>".into());
    }
    let env_b = GpuEnvMap { width: 8, height: 4, rgb: &vec![[0.0f32; 3]; 32], strength: 0.0 };
    let plane = quad_uv("plane");
    let p_obj = [GpuPathTraceObject { mesh: &plane, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 }];
    let p_img: [Option<GpuTexture<'_>>; 1] = [None];
    // Probe at (0.35, 0.0, 0.0) where cos(2.0 * 0.35) is cleanly nonzero!
    let bcfg = GpuPathTraceConfig {
        width: 8, height: 8, samples_per_pixel: 1, max_bounces: 1, seed: 244,
        cam_pos: [0.35, 0.0, 5.0], cam_target: [0.35, 0.0, 0.0], fov_deg: 0.02,
        aperture: 0.0, focus_dist: 5.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let mut parts = Vec::new();
    for (nm, st, ds, iv) in [
        ("bump_str1_dist05", 1.0f32, 0.5f32, 0.0f32),
        ("bump_str03_dist20", 0.3f32, 2.0f32, 0.0f32),
        ("bump_invert", 0.7f32, 1.2f32, 1.0f32),
    ] {
        let h = render_gpu_shader_trees_hdr_env(&p_obj, &bcfg, None, &[bump_tree(st, ds, iv, 2.0)], &p_img, &[], Some(&env_b))?;
        let v = h.color[4 * 8 + 4];
        parts.push(format!("\"{nm}\":[{},{},{}]", v[0], v[1], v[2]));
    }

    // AO Only Local: plane z=0 + separate wall object at x=0.5, z=0..2 -> Only Local ignores wall => 1.0!
    let g_ao = Mesh::new("ao_ground", vec![[-4.0, -4.0, 0.0], [4.0, -4.0, 0.0], [4.0, 4.0, 0.0], [-4.0, 4.0, 0.0]], vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }]);
    let w_ao = Mesh::new("ao_wall", vec![[0.5, -4.0, 0.0], [0.5, 4.0, 0.0], [0.5, 4.0, 2.0], [0.5, -4.0, 2.0]], vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }]);
    let ao_loc_tree = emit_shifted(
        vec![
            ShaderNode { id: "s".into(), kind: K::ValueFloat { value: 16.0 } },
            ShaderNode { id: "ol".into(), kind: K::ValueFloat { value: 1.0 } },
            ShaderNode { id: "ao".into(), kind: K::AmbientOcclusion { distance: 2.0 } },
        ],
        vec![
            ShaderLink { from: "s".into(), to: "ao".into(), to_socket: "Samples".into() },
            ShaderLink { from: "ol".into(), to: "ao".into(), to_socket: "Only Local".into() },
        ],
        "ao",
    );
    let ao_objs = [
        GpuPathTraceObject { mesh: &g_ao, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
        GpuPathTraceObject { mesh: &w_ao, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
    ];
    let ao_cfg = GpuPathTraceConfig {
        width: 8, height: 8, samples_per_pixel: 16, max_bounces: 1, seed: 244,
        cam_pos: [0.0, 0.0, 5.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 2.0,
        aperture: 0.0, focus_dist: 5.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let h_ao = render_gpu_shader_trees_hdr_env(&ao_objs, &ao_cfg, None, &[ao_loc_tree.clone(), ao_loc_tree], &[None, None], &[], Some(&env_b))?;
    let v_ao = h_ao.color[4 * 8 + 4];
    parts.push(format!("\"ao_only_local_ignores_wall\":[{},{},{}]", v_ao[0], v_ao[1], v_ao[2]));

    // BevelNormal on cube [-1..1]^3 right near edge x=+0.95, z=+1.0 (radius=0.3 -> blends +Z and +X normals!)
    let cube = Mesh::create_box("bev_cube", [2.0, 2.0, 2.0]);
    let bev_tree = emit_shifted(
        vec![
            ShaderNode { id: "s".into(), kind: K::ValueFloat { value: 16.0 } },
            ShaderNode { id: "bv".into(), kind: K::BevelNormal { radius: 0.3 } },
        ],
        vec![ShaderLink { from: "s".into(), to: "bv".into(), to_socket: "Samples".into() }],
        "bv",
    );
    let c_obj = [GpuPathTraceObject { mesh: &cube, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 }];
    let bv_cfg = GpuPathTraceConfig {
        width: 8, height: 8, samples_per_pixel: 64, max_bounces: 1, seed: 244,
        cam_pos: [0.95, 0.0, 5.0], cam_target: [0.95, 0.0, 1.0], fov_deg: 0.05,
        aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let h_bv = render_gpu_shader_trees_hdr_env(&c_obj, &bv_cfg, None, &[bev_tree.clone()], &p_img, &[], Some(&env_b))?;
    let v_bv = h_bv.color[4 * 8 + 4];
    parts.push(format!("\"bevel_cube_edge\":[{},{},{}]", v_bv[0], v_bv[1], v_bv[2]));
    // Center of +Z face (0, 0, 1) far from any edge -> unperturbed (0, 0, 1)!
    let bv_ctr_cfg = GpuPathTraceConfig { cam_pos: [0.0, 0.0, 5.0], cam_target: [0.0, 0.0, 1.0], samples_per_pixel: 8, ..bv_cfg };
    let h_bc = render_gpu_shader_trees_hdr_env(&c_obj, &bv_ctr_cfg, None, &[bev_tree], &p_img, &[], Some(&env_b))?;
    let v_bc = h_bc.color[4 * 8 + 4];
    parts.push(format!("\"bevel_cube_flat\":[{},{},{}]", v_bc[0], v_bc[1], v_bc[2]));

    std::fs::write(&args[1], format!("{{{}}}", parts.join(","))).map_err(|e| e.to_string())
}
