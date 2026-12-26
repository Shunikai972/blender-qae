//! Wave 240 differential harness:
//! - `NormalMap` (`TANGENT` str=0.8 & unbounded str=1.8, `WORLD` str=0.7, `BLENDER_WORLD` str=1.0)
//! - `RadialTiling` (`sides=6`, `roundness=0/1`, `normalize=0/1`, `Segment Coordinates`, `Segment ID`, `Max Unit`, `Bisector`)
//! - `AmbientOcclusion` multi-sample (`samples=8` unoccluded = 1.0, `samples=16` wall-occluded)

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

fn nm_tree(c: [f32; 3], strength: f32, space: f32) -> ShaderNodeTree {
    emit_shifted(
        vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: c } },
            ShaderNode { id: "s".into(), kind: K::ValueFloat { value: strength } },
            ShaderNode { id: "sp".into(), kind: K::ValueFloat { value: space } },
            ShaderNode { id: "n".into(), kind: K::NormalMap { strength } },
        ],
        vec![
            ShaderLink { from: "c".into(), to: "n".into(), to_socket: "Color".into() },
            ShaderLink { from: "s".into(), to: "n".into(), to_socket: "Strength".into() },
            ShaderLink { from: "sp".into(), to: "n".into(), to_socket: "Space".into() },
        ],
        "n",
    )
}

fn rt_tree(co: [f32; 3], sides: f32, roundness: f32, norm: f32, out_mode: f32) -> ShaderNodeTree {
    emit_shifted(
        vec![
            ShaderNode { id: "v".into(), kind: K::CombineXyz { x: co[0], y: co[1], z: co[2] } },
            ShaderNode { id: "r".into(), kind: K::ValueFloat { value: roundness } },
            ShaderNode { id: "nr".into(), kind: K::ValueFloat { value: norm } },
            ShaderNode { id: "om".into(), kind: K::ValueFloat { value: out_mode } },
            ShaderNode { id: "rt".into(), kind: K::RadialTiling { sides } },
        ],
        vec![
            ShaderLink { from: "v".into(), to: "rt".into(), to_socket: "Vector".into() },
            ShaderLink { from: "r".into(), to: "rt".into(), to_socket: "Roundness".into() },
            ShaderLink { from: "nr".into(), to: "rt".into(), to_socket: "Normalize".into() },
            ShaderLink { from: "om".into(), to: "rt".into(), to_socket: "Output Mode".into() },
        ],
        "rt",
    )
}

fn quad(name: &str, cx: f64) -> Mesh {
    let mut m = Mesh::new(
        name,
        vec![[cx - 1.0, -2.0, 0.0], [cx + 1.0, -2.0, 0.0], [cx + 1.0, 2.0, 0.0], [cx - 1.0, 2.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    // Match Blender's UVMap tangent frame (+X, +Y, +Z) for tangent-space normal maps.
    m.uv_layers.push(UvLayer {
        name: "UVMap".into(),
        face_corner_uvs: vec![vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]],
    });
    m
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave240_normal_ao_radial <out.json>".into());
    }
    let co = [0.4f32, 0.75, 0.0];
    let cases: Vec<(&str, ShaderNodeTree)> = vec![
        ("nm_tangent_str08", nm_tree([0.3, 0.7, 0.85], 0.8, 0.0)),
        ("nm_tangent_str18", nm_tree([0.3, 0.7, 0.85], 1.8, 0.0)),
        ("nm_world_str07", nm_tree([0.2, 0.65, 0.9], 0.7, 2.0)),
        ("nm_blender_world", nm_tree([0.35, 0.7, 0.8], 1.0, 4.0)),
        ("rt_seg_id", rt_tree(co, 6.0, 0.0, 0.0, 1.0)),
        ("rt_straight_raw", rt_tree(co, 6.0, 0.0, 0.0, 0.0)),
        ("rt_straight_norm", rt_tree(co, 6.0, 0.0, 1.0, 0.0)),
        ("rt_round_raw", rt_tree(co, 6.0, 1.0, 0.0, 0.0)),
        ("rt_round_norm", rt_tree(co, 6.0, 1.0, 1.0, 0.0)),
        ("rt_max_unit", rt_tree(co, 6.0, 0.0, 0.0, 2.0)),
        ("rt_bisector", rt_tree(co, 6.0, 0.0, 0.0, 3.0)),
        ("ao_unoccluded", emit_shifted(
            vec![ShaderNode { id: "s".into(), kind: K::ValueFloat { value: 8.0 } }, ShaderNode { id: "ao".into(), kind: K::AmbientOcclusion { distance: 2.0 } }],
            vec![ShaderLink { from: "s".into(), to: "ao".into(), to_socket: "Samples".into() }],
            "ao",
        )),
    ];
    let n = cases.len();
    let meshes: Vec<Mesh> = cases.iter().enumerate().map(|(i, (nm, _))| quad(nm, (i as f64) * 2.0)).collect();
    let objs: Vec<GpuPathTraceObject<'_>> = meshes.iter().map(|mesh| GpuPathTraceObject {
        mesh, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0,
    }).collect();
    let trees: Vec<ShaderNodeTree> = cases.iter().map(|(_, t)| t.clone()).collect();
    let imgs: Vec<Option<GpuTexture<'_>>> = vec![None; n];
    let env_b = GpuEnvMap { width: 8, height: 4, rgb: &vec![[0.0f32; 3]; 32], strength: 0.0 };
    let cx = (n as f32) - 1.0;
    let w = (n * 8) as u32;
    let cfg = GpuPathTraceConfig {
        width: w, height: 8, samples_per_pixel: 1, max_bounces: 1, seed: 240,
        cam_pos: [cx, 0.0, 100.0], cam_target: [cx, 0.0, 0.0],
        fov_deg: 2.0 * (0.01f32).atan().to_degrees(),
        aperture: 0.0, focus_dist: 100.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let hdr = render_gpu_shader_trees_hdr_env(&objs, &cfg, None, &trees, &imgs, &[], Some(&env_b))?;
    let mut parts: Vec<String> = cases.iter().enumerate().map(|(i, (k, _))| {
        let v = hdr.color[4 * (w as usize) + i * 8 + 4];
        format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2])
    }).collect();

    // Add a real wall-occluded multi-sample AO check (plane z=0, vertical wall x=0.5, z=0..2, dist=2.0)
    let g_ao = Mesh::new("ao_ground", vec![[-4.0, -4.0, 0.0], [4.0, -4.0, 0.0], [4.0, 4.0, 0.0], [-4.0, 4.0, 0.0]], vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }]);
    let w_ao = Mesh::new("ao_wall", vec![[0.5, -4.0, 0.0], [0.5, 4.0, 0.0], [0.5, 4.0, 2.0], [0.5, -4.0, 2.0]], vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }]);
    let ao_tree = ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "s".into(), kind: K::ValueFloat { value: 16.0 } },
            ShaderNode { id: "ao".into(), kind: K::AmbientOcclusion { distance: 2.0 } },
            ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        links: vec![
            ShaderLink { from: "s".into(), to: "ao".into(), to_socket: "Samples".into() },
            ShaderLink { from: "ao".into(), to: "em".into(), to_socket: "Color".into() },
        ],
        output_node: Some("em".into()),
        ..Default::default()
    };
    let ao_objs = vec![
        GpuPathTraceObject { mesh: &g_ao, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
        GpuPathTraceObject { mesh: &w_ao, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
    ];
    let ao_cfg = GpuPathTraceConfig {
        width: 8, height: 8, samples_per_pixel: 32, max_bounces: 1, seed: 240,
        cam_pos: [0.0, 0.0, 5.0], cam_target: [0.0, 0.0, 0.0],
        fov_deg: 2.0, aperture: 0.0, focus_dist: 5.0,
        sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let ao_hdr = render_gpu_shader_trees_hdr_env(&ao_objs, &ao_cfg, None, &[ao_tree.clone(), ao_tree], &[None, None], &[], Some(&env_b))?;
    let mut s = [0.0f64; 3];
    for c in &ao_hdr.color { s[0] += c[0] as f64; s[1] += c[1] as f64; s[2] += c[2] as f64; }
    let inv = 1.0 / ao_hdr.color.len() as f64;
    parts.push(format!("\"ao_wall_occluded\":[{},{},{}]", s[0] * inv + 4.0, s[1] * inv + 4.0, s[2] * inv + 4.0));
    std::fs::write(&args[1], format!("{{{}}}", parts.join(","))).map_err(|e| e.to_string())
}
