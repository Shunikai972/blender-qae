use aether_mcp::ops_wave139::execute;
use aether_mcp::AetherEngine;
use aether_rigging::{Armature, Bone};
use serde_json::json;

fn main() {
    let mut eng = AetherEngine::new(".");
    eng.call_tool("mesh.create", &json!({ "name": "Cube", "primitive": "cube", "size": 2.0 })).unwrap();
    let mut arm = Armature::new("Rig");
    arm.add_bone(Bone::new("Arm", None, [0.5, 0.0, 0.0], [1.0, 0.0, 0.0]));
    arm.add_bone(Bone::new("Leg", None, [-0.5, 0.0, 0.0], [-1.0, 0.0, 0.0]));
    arm.selected_bones.insert("Arm".into());
    arm.selected_bones.insert("Leg".into());
    eng.armatures.insert("Rig".into(), arm);

    execute(&mut eng, "armature.autoside_names", &json!({ "armature": "Rig" })).unwrap();
    let bone_names: Vec<String> = eng.armatures["Rig"].bones.iter().map(|b| b.name.clone()).collect();
    execute(&mut eng, "pose.rotation_mode_set", &json!({ "armature": "Rig", "type": "QUATERNION" })).unwrap();
    let rot_modes = eng.armatures["Rig"].rotation_modes.clone();
    execute(&mut eng, "action.previewrange_set", &json!({ "frame_start": 10, "frame_end": 120 })).unwrap();
    execute(&mut eng, "font.text_insert", &json!({ "text": "aether" })).unwrap();
    execute(&mut eng, "font.case_toggle", &json!({})).unwrap();
    execute(&mut eng, "brush.asset_activate", &json!({ "name": "Draw", "size": 30.0 })).unwrap();
    let br = execute(&mut eng, "brush.scale_size", &json!({ "scalar": 1.5 })).unwrap();
    let cy = execute(&mut eng, "curves.cyclic_toggle", &json!({ "object": "Cube" })).unwrap();

    println!("{}", json!({
        "bones": bone_names,
        "rot_modes": rot_modes,
        "preview_range": eng.w139.preview_range,
        "font_text": eng.w139.font.text,
        "brush_size": br["size"],
        "cyclic": cy["cyclic"],
    }));
}
