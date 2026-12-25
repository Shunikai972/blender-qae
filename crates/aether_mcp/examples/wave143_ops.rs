use aether_mcp::ops_wave143::execute;
use aether_mcp::AetherEngine;
use aether_modifiers::GpStroke;
use aether_sequencer::{Strip, StripKind};
use serde_json::json;

fn main() {
    let mut eng = AetherEngine::new(".");
    eng.call_tool("mesh.create", &json!({ "name": "Cube", "primitive": "cube", "size": 2.0 })).unwrap();
    // 1. Grease Pencil v3 layer + stroke + vertex color invert + simplify
    execute(&mut eng, "grease_pencil.layer_add", &json!({ "new_layer_name": "Ink" })).unwrap();
    eng.w143.gp.layers[1].frames.get_mut(&1).unwrap().strokes.push(GpStroke::line(vec![
        [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [3.0, 0.0, 0.0], [4.0, 0.0, 0.0],
    ]));
    execute(&mut eng, "grease_pencil.vertex_color_set", &json!({ "color": [0.25, 0.5, 0.75, 1.0] })).unwrap();
    execute(&mut eng, "grease_pencil.vertex_color_invert", &json!({})).unwrap();
    let gp_col = eng.w143.gp.layers[1].frames[&1].strokes[0].colors[0];
    execute(&mut eng, "grease_pencil.stroke_simplify", &json!({ "step": 1 })).unwrap();
    let gp_pts = eng.w143.gp.layers[1].frames[&1].strokes[0].points.len();

    // 2. Sequencer strip modifier + text + frame range + retiming key
    eng.sequencer.add_strip(Strip { name: "S1".into(), kind: StripKind::Color, channel: 1, frame_start: 5, frame_duration: 20, opacity: 1.0, source_ref: "c".into(), muted: false, locked: false });
    execute(&mut eng, "sequencer.strip_modifier_add", &json!({ "strip": "S1", "type": "COLOR_BALANCE" })).unwrap();
    execute(&mut eng, "sequencer.scene_frame_range_update", &json!({})).unwrap();
    execute(&mut eng, "sequencer.retiming_key_add", &json!({ "strip": "S1", "frame": 15 })).unwrap();
    execute(&mut eng, "sequencer.text_insert", &json!({ "string": "AETHER" })).unwrap();

    // 3. LineArt silhouette+crease edges on 2m cube
    let la = execute(&mut eng, "object.lineart_bake_strokes", &json!({ "object": "Cube", "view_dir": [1.0, 1.0, 0.5] })).unwrap();

    // 4. Paint linked vertex selection on cube
    let oid = eng.scene.find_by_name("Cube").unwrap().id;
    eng.scene.edit_selections.entry(oid).or_default().verts.insert(0);
    let lk = execute(&mut eng, "paint.vert_select_linked", &json!({ "object": "Cube" })).unwrap();

    // 5. Mask winding consistency (CW quad -> CCW)
    eng.w140.masks.push(aether_mcp::ops_wave140::MaskLayerState {
        name: "M".into(), vertices: vec![[0.0,0.0],[0.0,1.0],[1.0,1.0],[1.0,0.0]], feather: vec![0.0; 4],
        cyclic: true, hidden: false, parent: None,
    });
    execute(&mut eng, "mask.normals_make_consistent", &json!({})).unwrap();
    let mask_v0 = eng.w140.masks[0].vertices[0];

    println!("{}", json!({
        "gp_layers": eng.w143.gp.layers.len(),
        "gp_col": gp_col,
        "gp_pts": gp_pts,
        "seq_range": [eng.w143.seq.frame_range.0, eng.w143.seq.frame_range.1],
        "seq_mods": eng.w143.seq.strip_modifiers["S1"],
        "seq_text": eng.w143.seq.text_content,
        "lineart_edges": la["edges"],
        "linked_verts": lk["selected"],
        "mask_v0": mask_v0,
    }));
}
