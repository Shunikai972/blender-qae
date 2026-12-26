//! Wave 245 differential harness:
//! - `VectorTransform` (`WORLD <-> CAMERA` for `POINT`, `VECTOR`, `NORMAL` per `svm/vector_transform.h`)
//! - `RadialTiling` fractional rounded (`sides=5.4`, `roundness=0.4` & `1.0`, all 4 sub-regions!)

use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_env, GpuEnvMap, GpuPathTraceConfig, GpuPathTraceObject, GpuTexture,
};

fn emit_shifted(mut nodes: Vec<ShaderNode>, mut links: Vec<ShaderLink>, out_node: &str) -> ShaderNodeTree {
    nodes.push(ShaderNode { id: "off".into(), kind: K::RgbConstant { rgb: [20.0, 20.0, 20.0] } });
    nodes.push(ShaderNode { id: "bt".into(), kind: K::ValueFloat { value: 7.0 } });
    nodes.push(ShaderNode { id: "clm".into(), kind: K::ValueFloat { value: 0.0 } });
    nodes.push(ShaderNode { id: "sh".into(), kind: K::MixColor { factor: 1.0, a: [0.0; 3], b: [20.0; 3] } });
    nodes.push(ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } });
    links.push(ShaderLink { from: out_node.into(), to: "sh".into(), to_socket: "A".into() });
    links.push(ShaderLink { from: "off".into(), to: "sh".into(), to_socket: "B".into() });
    links.push(ShaderLink { from: "bt".into(), to: "sh".into(), to_socket: "Blend Type".into() });
    links.push(ShaderLink { from: "clm".into(), to: "sh".into(), to_socket: "Clamp Result".into() });
    links.push(ShaderLink { from: "sh".into(), to: "em".into(), to_socket: "Color".into() });
    ShaderNodeTree { nodes, links, output_node: Some("em".into()), ..Default::default() }
}

fn vt_tree(v: [f32; 3], vt: f32, fr: f32, to: f32) -> ShaderNodeTree {
    emit_shifted(
        vec![
            ShaderNode { id: "v".into(), kind: K::CombineXyz { x: v[0], y: v[1], z: v[2] } },
            ShaderNode { id: "t".into(), kind: K::ValueFloat { value: vt } },
            ShaderNode { id: "f".into(), kind: K::ValueFloat { value: fr } },
            ShaderNode { id: "o".into(), kind: K::ValueFloat { value: to } },
            ShaderNode { id: "vt".into(), kind: K::VectorTransform },
        ],
        vec![
            ShaderLink { from: "v".into(), to: "vt".into(), to_socket: "Vector".into() },
            ShaderLink { from: "t".into(), to: "vt".into(), to_socket: "Type".into() },
            ShaderLink { from: "f".into(), to: "vt".into(), to_socket: "From".into() },
            ShaderLink { from: "o".into(), to: "vt".into(), to_socket: "To".into() },
        ],
        "vt",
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
    Mesh::new(
        name,
        vec![[cx - 1.0, -2.0, 0.0], [cx + 1.0, -2.0, 0.0], [cx + 1.0, 2.0, 0.0], [cx - 1.0, 2.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    )
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave245_vtransform_rt_frac <out.json>".into());
    }
    let env_b = GpuEnvMap { width: 8, height: 4, rgb: &vec![[0.0f32; 3]; 32], strength: 0.0 };
    // Tilted camera looking at origin so cam_right/up/fwd are non-trivial 3D basis vectors!
    let cam_pos = [3.0f32, -4.0, 5.0];
    let vt_cases: Vec<(&str, ShaderNodeTree)> = vec![
        ("vt_pt_w2c", vt_tree([1.2, -0.7, 2.3], 0.0, 0.0, 2.0)),
        ("vt_pt_c2w", vt_tree([0.5, -1.0, -4.0], 0.0, 2.0, 0.0)),
        ("vt_vec_w2c", vt_tree([1.0, 2.0, -0.5], 1.0, 0.0, 2.0)),
        ("vt_vec_c2w", vt_tree([0.3, 0.8, -1.2], 1.0, 2.0, 0.0)),
        ("vt_nrm_w2c", vt_tree([0.0, 2.0, 0.0], 2.0, 0.0, 2.0)),
        ("vt_nrm_c2w", vt_tree([0.0, 3.0, -4.0], 2.0, 2.0, 0.0)),
    ];
    let mut parts = Vec::new();
    let v_mesh = quad("vt_quad", 0.0);
    let v_obj = [GpuPathTraceObject { mesh: &v_mesh, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 }];
    let v_img: [Option<GpuTexture<'_>>; 1] = [None];
    let v_cfg = GpuPathTraceConfig {
        width: 8, height: 8, samples_per_pixel: 1, max_bounces: 1, seed: 245,
        cam_pos, cam_target: [0.0, 0.0, 0.0], fov_deg: 20.0,
        aperture: 0.0, focus_dist: 7.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    for (nm, tr) in vt_cases {
        let h = render_gpu_shader_trees_hdr_env(&v_obj, &v_cfg, None, &[tr], &v_img, &[], Some(&env_b))?;
        let c = h.color[4 * 8 + 4];
        parts.push(format!("\"{nm}\":[{},{},{}]", c[0], c[1], c[2]));
    }

    // Fractional rounded RadialTiling (sides=5.4, roundness=0.4) hitting all 5 sub-branches:
    //   reg_str  = (0.5, 0.6)   ~50.2 deg
    //   reg_rnd  = (0.4, 0.8)   ~63.4 deg (near seg divider 66.67 deg)
    //   irr_str  = (0.95, -0.22) ~347.0 deg (inside irregular straight)
    //   irr_in   = (0.95, -0.05) ~357.0 deg (irregular rounded inner)
    //   irr_out  = (0.95, 0.05)  ~3.0 deg (irregular rounded outer)
    let rt_cases: Vec<(&str, ShaderNodeTree)> = vec![
        ("rt_fr_reg_str_raw", rt_tree([0.5, 0.6, 0.0], 5.4, 0.4, 0.0, 0.0)),
        ("rt_fr_reg_str_norm", rt_tree([0.5, 0.6, 0.0], 5.4, 0.4, 1.0, 0.0)),
        ("rt_fr_reg_rnd_norm", rt_tree([0.4, 0.8, 0.0], 5.4, 0.4, 1.0, 0.0)),
        ("rt_fr_irr_str_norm", rt_tree([0.95, -0.22, 0.0], 5.4, 0.4, 1.0, 0.0)),
        ("rt_fr_irr_in_norm", rt_tree([0.95, -0.05, 0.0], 5.4, 0.4, 1.0, 0.0)),
        ("rt_fr_irr_out_norm", rt_tree([0.95, 0.05, 0.0], 5.4, 0.4, 1.0, 0.0)),
        ("rt_fr_irr_in_width", rt_tree([0.95, -0.05, 0.0], 5.4, 0.4, 0.0, 2.0)),
        ("rt_fr_full_rnd", rt_tree([0.95, -0.22, 0.0], 5.4, 1.0, 1.0, 0.0)),
    ];
    let n = rt_cases.len();
    let meshes: Vec<Mesh> = rt_cases.iter().enumerate().map(|(i, (nm, _))| quad(nm, (i as f64) * 2.0)).collect();
    let objs: Vec<GpuPathTraceObject<'_>> = meshes.iter().map(|mesh| GpuPathTraceObject {
        mesh, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0,
    }).collect();
    let trees: Vec<ShaderNodeTree> = rt_cases.iter().map(|(_, t)| t.clone()).collect();
    let imgs: Vec<Option<GpuTexture<'_>>> = vec![None; n];
    let cx = (n as f32) - 1.0;
    let w = (n * 8) as u32;
    let r_cfg = GpuPathTraceConfig {
        width: w, height: 8, samples_per_pixel: 1, max_bounces: 1, seed: 245,
        cam_pos: [cx, 0.0, 100.0], cam_target: [cx, 0.0, 0.0],
        fov_deg: 2.0 * (0.01f32).atan().to_degrees(),
        aperture: 0.0, focus_dist: 100.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let rh = render_gpu_shader_trees_hdr_env(&objs, &r_cfg, None, &trees, &imgs, &[], Some(&env_b))?;
    for (i, (k, _)) in rt_cases.iter().enumerate() {
        let v = rh.color[4 * (w as usize) + i * 8 + 4];
        parts.push(format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]));
    }
    std::fs::write(&args[1], format!("{{{}}}", parts.join(","))).map_err(|e| e.to_string())
}
