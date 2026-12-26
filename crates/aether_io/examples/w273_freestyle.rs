#![forbid(unsafe_code)]
//! W273 differential runner for `io.freestyle` occlusion-aware view map & styled SVG export.
use aether_geometry::{Face, Mesh};
use aether_io::svg_freestyle::{build_view_map, export_svg_styled, FreestyleViewMapOptions};
use serde_json::{json, Value};
use std::fs;

fn load_mesh(v: &Value, name: &str) -> Mesh {
    let vertices: Vec<[f64; 3]> = serde_json::from_value(v["vertices"].clone()).unwrap();
    let faces_raw: Vec<Vec<u32>> = serde_json::from_value(v["faces"].clone()).unwrap();
    let faces = faces_raw
        .into_iter()
        .map(|verts| Face { vertices: verts, material_index: 0, smooth: false })
        .collect();
    Mesh::new(name, vertices, faces)
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let spec: Value = serde_json::from_str(&fs::read_to_string(&args[0]).unwrap()).unwrap();
    let front = load_mesh(&spec["front"], "Front");
    let back = load_mesh(&spec["back"], "Back");
    let cam_pos: [f64; 3] = serde_json::from_value(spec["cam_pos"].clone()).unwrap();
    let cam_target: [f64; 3] = serde_json::from_value(spec["cam_target"].clone()).unwrap();
    let fov_y_deg = spec["fov_y_deg"].as_f64().unwrap();
    let width = spec["width"].as_u64().unwrap() as u32;
    let height = spec["height"].as_u64().unwrap() as u32;

    let opts = FreestyleViewMapOptions {
        cam_pos,
        cam_target,
        fov_y_deg,
        width,
        height,
        crease_angle_rad: 60.0_f64.to_radians(),
        include_hidden: true,
        samples_per_edge: 16,
    };
    let segs = build_view_map(&[&front, &back], &opts);
    let svg = export_svg_styled(width, height, &segs);

    // Also single-cube baseline check
    let cube_opts = FreestyleViewMapOptions {
        cam_pos: [3.2, -3.2, 2.2],
        cam_target: [0.0, 0.0, 0.0],
        fov_y_deg: 45.0,
        width: 640,
        height: 480,
        crease_angle_rad: 60.0_f64.to_radians(),
        include_hidden: true,
        samples_per_edge: 4,
    };
    let cube_segs = build_view_map(&[&front], &cube_opts);
    let cube_vis = cube_segs.iter().filter(|s| s.visible).count();
    let cube_hid = cube_segs.iter().filter(|s| !s.visible).count();

    let segs_json: Vec<Value> = segs
        .iter()
        .map(|s| {
            json!({
                "mesh_index": s.mesh_index,
                "edge": s.edge,
                "a": s.a,
                "b": s.b,
                "depth": s.depth,
                "kind": s.kind.as_str(),
                "visible": s.visible,
            })
        })
        .collect();
    println!(
        "{}",
        json!({
            "segments": segs_json,
            "svg_line_count": svg.matches("<line ").count(),
            "svg_has_dasharray": svg.contains("stroke-dasharray="),
            "svg_has_opacity": svg.contains("stroke-opacity="),
            "depth_sorted_desc": segs.windows(2).all(|w| w[0].depth >= w[1].depth),
            "cube_vis": cube_vis,
            "cube_hid": cube_hid,
        })
    );
}
