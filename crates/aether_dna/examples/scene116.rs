//! Wave 116 standalone template-free Blender 5.2.2 LTS `GreasePencil` v3 generator.
use aether_dna::{export_full_blend_scene, BlendFullScene, BlendGreasePencilSpec};
use aether_math::Transform;
use std::fs;
use std::path::PathBuf;

fn main() {
    let dir = PathBuf::from(std::env::args().nth(1).expect("dir"));
    let pts = [[0.0f32, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.5, 0.5], [0.0, 1.5, 0.5]];
    let rad = [0.05f32, 0.1, 0.08, 0.03];
    let gps = [BlendGreasePencilSpec {
        name: "SketchObj",
        layer_name: "InkLines",
        frame: 1,
        points: &pts,
        radii: &rad,
        transform: Transform::default(),
        parent: None,
        collection: None,
    }];
    for (fname, zstd) in [("gp116_raw.blend", false), ("gp116_zstd.blend", true)] {
        let bytes = export_full_blend_scene(&BlendFullScene {
            fps: 24,
            compress_zstd: zstd,
            materials: &[],
            meshes: &[],
            cameras: &[],
            lights: &[],
            armatures: &[],
            actions: &[],
            constraints: &[],
            nla_strips: &[],
            drivers: &[],
            geo_node_trees: &[],
            grease_pencils: &gps,
        })
        .unwrap();
        fs::write(dir.join(fname), &bytes).unwrap();
    }
    println!("ok");
}
