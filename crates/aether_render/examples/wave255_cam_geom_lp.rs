use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees_hdr_lights, GpuPathTraceConfig, GpuPathTraceObject,
};

fn tilted_plane(flip: bool) -> Mesh {
    // Same transform as Blender primitive_plane_add(size=4.0, location=(0.2, 0.1, 0.0), rotation=(1.2, 0.0, 0.3))
    let (rx, rz) = (1.2_f64, 0.3_f64);
    let (cx, sx) = (rx.cos(), rx.sin());
    let (cz, sz) = (rz.cos(), rz.sin());
    let xform = |p: [f64; 3]| -> [f64; 3] {
        let y1 = p[1] * cx - p[2] * sx;
        let z1 = p[1] * sx + p[2] * cx;
        let x2 = p[0] * cz - y1 * sz;
        let y2 = p[0] * sz + y1 * cz;
        [x2 + 0.2, y2 + 0.1, z1]
    };
    let mut verts = vec![
        xform([-2.0, -2.0, 0.0]),
        xform([2.0, -2.0, 0.0]),
        xform([2.0, 2.0, 0.0]),
        xform([-2.0, 2.0, 0.0]),
    ];
    let face = if flip {
        Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }
    } else {
        Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }
    };
    Mesh::new("Plane", std::mem::take(&mut verts), vec![face])
}

fn plain_plane(y: f64, size: f64, flip: bool) -> Mesh {
    let h = size * 0.5;
    let verts = vec![[-h, y, -h], [h, y, -h], [h, y, h], [-h, y, h]];
    let face = if flip {
        Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }
    } else {
        Face { vertices: vec![0, 3, 2, 1], material_index: 0, smooth: false }
    };
    Mesh::new("P", verts, vec![face])
}

fn remap_emission_tree(kind: K, out_idx: f32, remap: bool) -> ShaderNodeTree {
    let mut nodes = vec![
        ShaderNode { id: "o".into(), kind: K::ValueFloat { value: out_idx } },
        ShaderNode { id: "n".into(), kind },
        ShaderNode { id: "e".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
    ];
    let mut links = vec![ShaderLink { from: "o".into(), to: "n".into(), to_socket: "Output".into() }];
    if remap {
        nodes.push(ShaderNode { id: "vm".into(), kind: K::ValueFloat { value: 1.0 } });
        nodes.push(ShaderNode { id: "f0".into(), kind: K::ValueFloat { value: -1.0 } });
        nodes.push(ShaderNode { id: "f1".into(), kind: K::ValueFloat { value: 1.0 } });
        nodes.push(ShaderNode { id: "t0".into(), kind: K::ValueFloat { value: 0.0 } });
        nodes.push(ShaderNode { id: "t1".into(), kind: K::ValueFloat { value: 1.0 } });
        nodes.push(ShaderNode {
            id: "mr".into(),
            kind: K::MapRange { from_min: -1.0, from_max: 1.0, to_min: 0.0, to_max: 1.0 },
        });
        links.push(ShaderLink { from: "vm".into(), to: "mr".into(), to_socket: "Vector Mode".into() });
        links.push(ShaderLink { from: "n".into(), to: "mr".into(), to_socket: "Vector".into() });
        links.push(ShaderLink { from: "f0".into(), to: "mr".into(), to_socket: "From Min".into() });
        links.push(ShaderLink { from: "f1".into(), to: "mr".into(), to_socket: "From Max".into() });
        links.push(ShaderLink { from: "t0".into(), to: "mr".into(), to_socket: "To Min".into() });
        links.push(ShaderLink { from: "t1".into(), to: "mr".into(), to_socket: "To Max".into() });
        links.push(ShaderLink { from: "mr".into(), to: "e".into(), to_socket: "Color".into() });
    } else {
        links.push(ShaderLink { from: "n".into(), to: "e".into(), to_socket: "Color".into() });
    }
    ShaderNodeTree { nodes, links, output_node: Some("e".into()), ..Default::default() }
}

fn mirror_bounce_lp_tree(lp_out: f32) -> ShaderNodeTree {
    ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "o".into(), kind: K::ValueFloat { value: lp_out } },
            ShaderNode { id: "lp".into(), kind: K::LightPath },
            ShaderNode { id: "e".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
        ],
        links: vec![
            ShaderLink { from: "o".into(), to: "lp".into(), to_socket: "Output".into() },
            ShaderLink { from: "lp".into(), to: "e".into(), to_socket: "Color".into() },
        ],
        output_node: Some("e".into()), ..Default::default()
    }
}

fn shadow_test_tree(pass_on_shadow: bool) -> ShaderNodeTree {
    let (a_kind, b_kind) = if pass_on_shadow {
        (K::BsdfDiffuse { roughness: 0.0 }, K::BsdfTransparent)
    } else {
        (K::BsdfTransparent, K::BsdfDiffuse { roughness: 0.0 })
    };
    ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "o".into(), kind: K::ValueFloat { value: 1.0 } }, // Is Shadow Ray
            ShaderNode { id: "lp".into(), kind: K::LightPath },
            ShaderNode { id: "a".into(), kind: a_kind },
            ShaderNode { id: "b".into(), kind: b_kind },
            ShaderNode { id: "m".into(), kind: K::MixShader { factor: 0.0 } },
        ],
        links: vec![
            ShaderLink { from: "o".into(), to: "lp".into(), to_socket: "Output".into() },
            ShaderLink { from: "lp".into(), to: "m".into(), to_socket: "Factor".into() },
            ShaderLink { from: "a".into(), to: "m".into(), to_socket: "A".into() },
            ShaderLink { from: "b".into(), to: "m".into(), to_socket: "B".into() },
        ],
        output_node: Some("m".into()), ..Default::default()
    }
}

fn main() {
    let cfg = GpuPathTraceConfig {
        width: 4, height: 4, samples_per_pixel: 64, max_bounces: 3, seed: 255,
        cam_pos: [0.0, -4.0, 0.5], cam_target: [0.3, 0.0, 0.2], fov_deg: 2.0,
        aperture: 0.0, focus_dist: 4.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let tp = tilted_plane(false);
    let obj_t = GpuPathTraceObject { mesh: &tp, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
    let r1 = |t: ShaderNodeTree| -> [f32; 3] {
        render_gpu_shader_trees_hdr_lights(&[obj_t.clone()], &cfg, None, &[t], &[None], &[], true).unwrap().color[2 * 4 + 2]
    };

    let cam_view_vec = r1(remap_emission_tree(K::CameraData, 0.0, true));
    let cam_z_depth = r1(remap_emission_tree(K::CameraData, 1.0, false));
    let cam_dist = r1(remap_emission_tree(K::CameraData, 2.0, false));
    let geom_pos = r1(remap_emission_tree(K::NewGeometry, 0.0, true));
    let geom_normal = r1(remap_emission_tree(K::NewGeometry, 1.0, true));
    let geom_incoming = r1(remap_emission_tree(K::NewGeometry, 4.0, true));

    let tp_flip = tilted_plane(true);
    let obj_tf = GpuPathTraceObject { mesh: &tp_flip, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 };
    let geom_backfacing = render_gpu_shader_trees_hdr_lights(
        &[obj_tf], &cfg, None, &[remap_emission_tree(K::NewGeometry, 6.0, false)], &[None], &[], true,
    ).unwrap().color[2 * 4 + 2];

    let lp_cam_ray = r1(remap_emission_tree(K::LightPath, 0.0, false));
    let lp_ray_len = r1(remap_emission_tree(K::LightPath, 8.0, false));

    // Mirror bounce LightPath checks: mirror at y=0 facing -Y, emitter behind camera at y=-4 facing +Y.
    let cfg_m = GpuPathTraceConfig {
        width: 4, height: 4, samples_per_pixel: 64, max_bounces: 3, seed: 255,
        cam_pos: [0.0, -3.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 2.0,
        aperture: 0.0, focus_dist: 3.0, sun_dir: [0.0, 0.0, 1.0], sun_intensity: 0.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let mir_mesh = plain_plane(0.0, 4.0, false);
    let em_mesh = plain_plane(-4.0, 8.0, true);
    let mirror_tree = ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [1.0; 3] } },
            ShaderNode { id: "p".into(), kind: K::PrincipledBsdf { metallic: 1.0, roughness: 0.0, emission_strength: 0.0 } },
        ],
        links: vec![ShaderLink { from: "c".into(), to: "p".into(), to_socket: "Base Color".into() }],
        output_node: Some("p".into()), ..Default::default()
    };
    let r_mir = |lp_out: f32| -> [f32; 3] {
        render_gpu_shader_trees_hdr_lights(
            &[
                GpuPathTraceObject { mesh: &mir_mesh, albedo: [1.0; 3], roughness: 0.0, metallic: 1.0, emission: 0.0 },
                GpuPathTraceObject { mesh: &em_mesh, albedo: [1.0; 3], roughness: 0.0, metallic: 0.0, emission: 0.0 },
            ],
            &cfg_m, None,
            &[mirror_tree.clone(), mirror_bounce_lp_tree(lp_out)],
            &[None, None], &[], true,
        ).unwrap().color[2 * 4 + 2]
    };
    let lp_refl_ray = r_mir(5.0);
    let lp_refl_cam = r_mir(0.0);
    let lp_refl_ray_depth = r_mir(9.0);
    let lp_refl_glossy_depth = r_mir(11.0);

    // Shadow ray check: floor at y=0 lit by angled sun (0, -1, 1), blocker at z=1.5 strictly off camera ray.
    let cfg_s = GpuPathTraceConfig {
        width: 4, height: 4, samples_per_pixel: 64, max_bounces: 3, seed: 255,
        cam_pos: [0.0, -3.0, 0.0], cam_target: [0.0, 0.0, 0.0], fov_deg: 2.0,
        aperture: 0.0, focus_dist: 3.0, sun_dir: [0.0, -1.0, 1.0], sun_intensity: 3.0,
        cam_pos_end: None, cam_target_end: None, fog_density: 0.0, fog_color: [0.0; 3], use_aces: false,
    };
    let fl_mesh = plain_plane(0.0, 4.0, false);
    let bl_mesh = Mesh::new(
        "Bl",
        vec![[-2.0, -3.5, 1.5], [2.0, -3.5, 1.5], [2.0, 0.5, 1.5], [-2.0, 0.5, 1.5]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    let floor_tree = ShaderNodeTree {
        nodes: vec![
            ShaderNode { id: "c".into(), kind: K::RgbConstant { rgb: [0.8; 3] } },
            ShaderNode { id: "d".into(), kind: K::BsdfDiffuse { roughness: 0.0 } },
        ],
        links: vec![ShaderLink { from: "c".into(), to: "d".into(), to_socket: "Color".into() }],
        output_node: Some("d".into()), ..Default::default()
    };
    let r_sh = |pass_on_shadow: bool| -> [f32; 3] {
        render_gpu_shader_trees_hdr_lights(
            &[
                GpuPathTraceObject { mesh: &fl_mesh, albedo: [0.8; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
                GpuPathTraceObject { mesh: &bl_mesh, albedo: [0.0; 3], roughness: 1.0, metallic: 0.0, emission: 0.0 },
            ],
            &cfg_s, None,
            &[floor_tree.clone(), shadow_test_tree(pass_on_shadow)],
            &[None, None], &[], true,
        ).unwrap().color[2 * 4 + 2]
    };
    let lp_shadow_blocks = r_sh(false);
    let lp_shadow_passes = r_sh(true);

    println!(
        "{{\"cam_view_vec\":[{},{},{}],\"cam_z_depth\":[{},{},{}],\"cam_dist\":[{},{},{}],\"geom_pos\":[{},{},{}],\"geom_normal\":[{},{},{}],\"geom_incoming\":[{},{},{}],\"geom_backfacing\":[{},{},{}],\"lp_cam_ray\":[{},{},{}],\"lp_ray_len\":[{},{},{}],\"lp_refl_ray\":[{},{},{}],\"lp_refl_cam\":[{},{},{}],\"lp_refl_ray_depth\":[{},{},{}],\"lp_refl_glossy_depth\":[{},{},{}],\"lp_shadow_blocks\":[{},{},{}],\"lp_shadow_passes\":[{},{},{}]}}",
        cam_view_vec[0], cam_view_vec[1], cam_view_vec[2],
        cam_z_depth[0], cam_z_depth[1], cam_z_depth[2],
        cam_dist[0], cam_dist[1], cam_dist[2],
        geom_pos[0], geom_pos[1], geom_pos[2],
        geom_normal[0], geom_normal[1], geom_normal[2],
        geom_incoming[0], geom_incoming[1], geom_incoming[2],
        geom_backfacing[0], geom_backfacing[1], geom_backfacing[2],
        lp_cam_ray[0], lp_cam_ray[1], lp_cam_ray[2],
        lp_ray_len[0], lp_ray_len[1], lp_ray_len[2],
        lp_refl_ray[0], lp_refl_ray[1], lp_refl_ray[2],
        lp_refl_cam[0], lp_refl_cam[1], lp_refl_cam[2],
        lp_refl_ray_depth[0], lp_refl_ray_depth[1], lp_refl_ray_depth[2],
        lp_refl_glossy_depth[0], lp_refl_glossy_depth[1], lp_refl_glossy_depth[2],
        lp_shadow_blocks[0], lp_shadow_blocks[1], lp_shadow_blocks[2],
        lp_shadow_passes[0], lp_shadow_passes[1], lp_shadow_passes[2],
    );
}
