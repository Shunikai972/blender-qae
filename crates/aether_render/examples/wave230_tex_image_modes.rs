//! Wave 230 differential harness: `ShaderNodeTexImage` exact Cycles extension
//! (`REPEAT`, `EXTEND`, `CLIP`, `MIRROR`), interpolation (`LINEAR`, `CLOSEST`, `CUBIC`)
//! and `sRGB -> Linear` conversion on a real 4x4 PNG texture.

use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_env, GpuEnvMap, GpuPathTraceConfig, GpuPathTraceObject, GpuTexture,
};

fn patch_at_z0() -> Mesh {
    Mesh::new(
        "Patch",
        vec![[-2.0, -2.0, 0.0], [2.0, -2.0, 0.0], [2.0, 2.0, 0.0], [-2.0, 2.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    )
}

fn eval_tex(rgba: &[u8], uv_pt: [f32; 3], ext: f32, interp: f32, srgb: f32) -> Result<[f32; 3], String> {
    let mesh = patch_at_z0();
    let objs = [GpuPathTraceObject { mesh: &mesh, albedo: [1.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 }];
    let env_b = GpuEnvMap { width: 8, height: 4, rgb: &vec![[0.0f32; 3]; 32], strength: 0.0 };
    let tex = GpuTexture { width: 4, height: 4, rgba8: rgba };
    let tree = ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "uv".into(), kind: K::CombineXyz { x: uv_pt[0], y: uv_pt[1], z: uv_pt[2] } },
            ShaderNode { id: "e".into(), kind: K::ValueFloat { value: ext } },
            ShaderNode { id: "i".into(), kind: K::ValueFloat { value: interp } },
            ShaderNode { id: "s".into(), kind: K::ValueFloat { value: srgb } },
            ShaderNode { id: "ti".into(), kind: K::TexImage { tint: [1.0; 3] } },
            ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        links: vec![
            ShaderLink { from: "uv".into(), to: "ti".into(), to_socket: "Vector".into() },
            ShaderLink { from: "e".into(), to: "ti".into(), to_socket: "Extension".into() },
            ShaderLink { from: "i".into(), to: "ti".into(), to_socket: "Interpolation".into() },
            ShaderLink { from: "s".into(), to: "ti".into(), to_socket: "sRGB".into() },
            ShaderLink { from: "ti".into(), to: "em".into(), to_socket: "Color".into() },
        ],
        output_node: Some("em".into()),
        ..Default::default()
    };
    let cfg = GpuPathTraceConfig {
        width: 17, height: 17, samples_per_pixel: 4, max_bounces: 1, seed: 230,
        cam_pos: [0.0, 0.0, 4.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 0.02,
        aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    Ok(render_gpu_shader_trees_hdr_env(&objs, &cfg, None, &[tree], &[Some(tex)], &[], Some(&env_b))?.color[8 * 17 + 8])
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        return Err("Usage: wave230_tex_image_modes <rgba_raw> <out.json>".into());
    }
    let rgba = std::fs::read(&args[1]).map_err(|e| e.to_string())?;
    let cases = [
        ("tex_linear_repeat", eval_tex(&rgba, [1.31, -0.22, 0.0], 0.0, 0.0, 0.0)?),
        ("tex_linear_extend", eval_tex(&rgba, [1.31, -0.22, 0.0], 1.0, 0.0, 0.0)?),
        ("tex_linear_clip_edge", eval_tex(&rgba, [1.06, 0.37, 0.0], 2.0, 0.0, 0.0)?),
        ("tex_linear_clip_out", eval_tex(&rgba, [1.5, 0.37, 0.0], 2.0, 0.0, 0.0)?),
        ("tex_linear_mirror", eval_tex(&rgba, [1.31, -0.22, 0.0], 3.0, 0.0, 0.0)?),
        ("tex_closest_repeat", eval_tex(&rgba, [1.31, -0.22, 0.0], 0.0, 1.0, 0.0)?),
        ("tex_closest_mirror", eval_tex(&rgba, [-0.15, 1.18, 0.0], 3.0, 1.0, 0.0)?),
        ("tex_cubic_repeat", eval_tex(&rgba, [0.43, 0.61, 0.0], 0.0, 2.0, 0.0)?),
        ("tex_cubic_extend", eval_tex(&rgba, [1.08, -0.12, 0.0], 1.0, 2.0, 0.0)?),
        ("tex_cubic_clip_edge", eval_tex(&rgba, [0.98, 0.03, 0.0], 2.0, 2.0, 0.0)?),
        ("tex_cubic_mirror", eval_tex(&rgba, [-0.18, 1.27, 0.0], 3.0, 2.0, 0.0)?),
        ("tex_srgb_linear", eval_tex(&rgba, [0.38, 0.62, 0.0], 0.0, 0.0, 1.0)?),
    ];
    let mut s = String::from("{");
    for (i, (k, v)) in cases.iter().enumerate() {
        if i > 0 { s.push(','); }
        s.push_str(&format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]));
    }
    s.push('}');
    std::fs::write(&args[2], s).map_err(|e| e.to_string())
}
