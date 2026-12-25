use aether_geometry::Mesh;
use aether_math::Transform;
use aether_mcp::{ops_wave152, ops_wave153, AetherEngine};
use aether_modifiers::{GpDrawing, GpStroke};
use aether_sequencer::{Strip, StripKind};
use serde_json::json;
use std::env;

fn main() {
    let dir = env::args().nth(1).expect("usage: wave153_exports <rel_dir>");
    let mut eng = AetherEngine::new(".");
    eng.scene.fps = 24.0;
    eng.scene.add_object(
        "TestBox",
        Mesh::create_box("TestBox", [2.0, 3.0, 4.0]),
        Transform { location: [1.0, -2.0, 0.5], ..Transform::default() },
    );
    eng.w143.gp.layers[0].frames.insert(
        1,
        GpDrawing { frame: 1, strokes: vec![GpStroke::line(vec![[0.0, 0.0, 0.0], [1.0, 2.0, 0.0]])] },
    );
    eng.w143.gp.layers[0].frames.insert(
        5,
        GpDrawing { frame: 5, strokes: vec![GpStroke::line(vec![[0.0, 4.0, 0.0], [1.0, 6.0, 0.0]])] },
    );
    ops_wave153::execute(&mut eng, "grease_pencil.interpolate_sequence", &json!({ "frame_a": 1, "frame_b": 5 })).unwrap();
    eng.sequencer.strips.push(Strip {
        name: "Hello".into(),
        kind: StripKind::Color,
        channel: 1,
        frame_start: 1,
        frame_duration: 24,
        opacity: 1.0,
        source_ref: "Hello".into(),
        muted: false,
        locked: false,
    });
    let r1 = ops_wave152::execute(&mut eng, "wm.collection_export_all", &json!({ "directory": dir })).unwrap();
    let r2 = ops_wave152::execute(&mut eng, "wm.grease_pencil_export_svg", &json!({ "filepath": format!("{dir}/gp.svg") })).unwrap();
    let r3 = ops_wave152::execute(&mut eng, "sequencer.export_subtitles", &json!({ "filepath": format!("{dir}/subs.srt") })).unwrap();
    println!("{}", json!({ "obj": r1, "svg": r2, "srt": r3 }));
}
