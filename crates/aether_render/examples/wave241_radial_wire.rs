//! Wave 241 differential harness:
//! - `RadialTiling` beveled integer polygon (`sides=6.0`, `roundness=0.4`, rounded & straight segments, raw & norm, width, rot)
//! - `RadialTiling` fractional sides (`sides=5.4`, `roundness=0.0`, regular & irregular last segment, raw & norm, seg_id, width, rot)
//! - `Wireframe` exact Cycles metric half-width edge distance (`svm/wireframe.h:65-78`)

use aether_geometry::{Face, Mesh};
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
    Mesh::new(
        name,
        vec![[cx - 1.0, -2.0, 0.0], [cx + 1.0, -2.0, 0.0], [cx + 1.0, 2.0, 0.0], [cx - 1.0, 2.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    )
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave241_radial_wire <out.json>".into());
    }
    // Bevel hexagon (sides=6, roundness=0.4):
    //   co_round = (0.9, 0.08, 0.0) sits near the rounded divider (angle ~5 deg < bevel_start)
    //   co_str   = (0.4, 0.75, 0.0) sits on the straight segment (angle ~61.9 deg -> sda ~1.9 deg? wait: 30 deg bisector!
    //   Let's pick co_str = (0.7, 0.45, 0.0) -> angle = 32.7 deg, right near 30 deg bisector of segment 0!)
    let co_round = [0.9f32, 0.08, 0.0];
    let co_str = [0.7f32, 0.45, 0.0];
    // Fractional sides = 5.4 (seg_a = 66.667 deg, 5 regular = 333.33 deg, last irregular = 26.67 deg):
    let co_reg = [0.5f32, 0.6, 0.0]; // ~50.2 deg (regular segment 0)
    let co_irr = [0.95f32, -0.2, 0.0]; // ~348.1 deg (irregular last segment 5)
    let cases: Vec<(&str, ShaderNodeTree)> = vec![
        ("rt_bev_round_raw", rt_tree(co_round, 6.0, 0.4, 0.0, 0.0)),
        ("rt_bev_round_norm", rt_tree(co_round, 6.0, 0.4, 1.0, 0.0)),
        ("rt_bev_str_raw", rt_tree(co_str, 6.0, 0.4, 0.0, 0.0)),
        ("rt_bev_str_norm", rt_tree(co_str, 6.0, 0.4, 1.0, 0.0)),
        ("rt_bev_width", rt_tree(co_round, 6.0, 0.4, 0.0, 2.0)),
        ("rt_frac_reg_raw", rt_tree(co_reg, 5.4, 0.0, 0.0, 0.0)),
        ("rt_frac_reg_norm", rt_tree(co_reg, 5.4, 0.0, 1.0, 0.0)),
        ("rt_frac_irr_raw", rt_tree(co_irr, 5.4, 0.0, 0.0, 0.0)),
        ("rt_frac_irr_norm", rt_tree(co_irr, 5.4, 0.0, 1.0, 0.0)),
        ("rt_frac_irr_id", rt_tree(co_irr, 5.4, 0.0, 0.0, 1.0)),
        ("rt_frac_irr_width", rt_tree(co_irr, 5.4, 0.0, 0.0, 2.0)),
        ("rt_frac_irr_rot", rt_tree(co_irr, 5.4, 0.0, 0.0, 3.0)),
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
        width: w, height: 8, samples_per_pixel: 1, max_bounces: 1, seed: 241,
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

    // Wireframe exact metric half-width check on a single triangle (-2,-1,0), (2,-1,0), (0,3,0)
    // Edge y=-1 has half-width 0.3 for Size=0.6 -> y=-0.80 hits (d=0.20 < 0.30), y=-0.50 misses (d=0.50 > 0.30).
    let tri = Mesh::new(
        "wire_tri",
        vec![[-2.0, -1.0, 0.0], [2.0, -1.0, 0.0], [0.0, 3.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2], material_index: 0, smooth: false }],
    );
    let wf_tree = emit_shifted(
        vec![ShaderNode { id: "wf".into(), kind: K::Wireframe { size: 0.6 } }],
        vec![],
        "wf",
    );
    for (nm, px, py) in [("wire_edge_hit", 0.0f32, -0.80f32), ("wire_edge_near_miss", 0.0f32, -0.60f32), ("wire_center_miss", 0.0f32, 0.50f32)] {
        let wcfg = GpuPathTraceConfig {
            width: 8, height: 8, samples_per_pixel: 1, max_bounces: 1, seed: 241,
            cam_pos: [px, py, 100.0], cam_target: [px, py, 0.0],
            fov_deg: 0.01, aperture: 0.0, focus_dist: 100.0,
            sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
            cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
        };
        let wh = render_gpu_shader_trees_hdr_env(
            &[GpuPathTraceObject { mesh: &tri, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 }],
            &wcfg, None, &[wf_tree.clone()], &[None], &[], Some(&env_b),
        )?;
        let v = wh.color[4 * 8 + 4];
        parts.push(format!("\"{nm}\":[{},{},{}]", v[0], v[1], v[2]));
    }
    std::fs::write(&args[1], format!("{{{}}}", parts.join(","))).map_err(|e| e.to_string())
}
