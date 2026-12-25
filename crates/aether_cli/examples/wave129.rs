#![forbid(unsafe_code)]
use aether_geometry::{Face, Mesh};
use aether_math::Transform;
use aether_mcp::{bridge::run_bridge_command, AetherEngine};
use aether_scene::{Scene, TransactionManager};
use aether_semantics::RelationProvenance::*;
use serde_json::{json, to_vec};
use std::{
    fs,
    path::{Path, PathBuf},
};

fn sample() -> Scene {
    let mut scene = Scene::new("Validation");
    let id = scene.add_object(
        "Lower",
        Mesh::create_box("Lower", [2., 4., 6.]),
        Transform::default(),
    );
    let other = scene.add_object(
        "Upper<&>",
        Mesh::create_box("Upper", [2.; 3]),
        Transform {
            location: [0., 0., 6.],
            ..Default::default()
        },
    );
    scene.semantics.set_role(id, "base", UserDeclared, 1.);
    scene.semantics.set_role(other, "cover", ModelEstimated, 1.);
    scene.refresh_spatial_semantics(1e-6);
    scene
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = PathBuf::from(std::env::args_os().nth(1).expect("temporary directory"));
    let mut e = AetherEngine::new(root);
    e.scene = sample();
    let ids = |s: &Scene| {
        s.objects
            .values()
            .map(|o| [o.id.0, o.mesh_id.0])
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(&e.scene), ids(&sample()));
    let initial = to_vec(&e.scene)?;
    let path = dir.join("state.json");
    e.scene.save_json(&path)?;
    let mut reloaded = Scene::load_json(&path)?;
    assert_eq!(initial, to_vec(&reloaded)?);
    let next = e.scene.allocator.peek_next();
    let new_id = reloaded.add_object(
        "new",
        Mesh::create_box("new", [1.; 3]),
        Transform::default(),
    );
    assert_eq!(new_id.0, next);
    assert!(ids(&e.scene).iter().flatten().all(|v| *v < next));

    let mut tx = TransactionManager::default();
    tx.begin("move", &e.scene)?;
    e.scene.set_location("Upper<&>", [0., 0., 2.5])?;
    e.scene.refresh_spatial_semantics(1e-6);
    let moved = e.scene.clone();
    assert_eq!(tx.preview(&e.scene)?.entries.len(), 1);
    e.scene = tx.rollback()?;
    assert_eq!(initial, to_vec(&e.scene)?);
    tx.begin("apply", &e.scene)?;
    assert_eq!(tx.commit(&moved)?.entries.len(), 1);
    let undo = tx.undo(&moved).unwrap();
    assert_eq!(initial, to_vec(&undo)?);
    let redo = tx.redo(&undo).unwrap();
    assert_eq!(to_vec(&moved)?, to_vec(&redo)?);
    let history = [&undo, &redo].map(|s| s.find_by_name("Upper<&>").unwrap().transform.location);
    fs::write(
        dir.join("panel.html"),
        aether_ui::render_supervision_html(&e),
    )?;
    let mut matches = Vec::new();
    for q in [
        "SELECT edges FROM Lower WHERE length > 3",
        "SELECT edges FROM Lower WHERE x = 1 AND length = 4",
        "SELECT vertices FROM Lower WHERE z > 0 AND x < 0",
        "SELECT faces FROM Lower WHERE area > 10",
        "SELECT faces FROM Lower WHERE region = top AND normal_z > 0",
        "SELECT faces FROM Lower WHERE sides = 4 AND material_index = 0 AND normal_y != 0",
        "SELECT faces FROM Lower WHERE region != front AND y < 0",
        "SELECT vertices FROM \"Upper<&>\" WHERE z >= 7",
    ] {
        let r = e.call_tool("geometry.query", &json!({"query":q}))?;
        matches.push(r["result"]["matched_count"].as_u64().unwrap());
    }
    for q in [
        "SELECT edges WHERE area > 1",
        "SELECT vertices WHERE bogus = 0",
        "MEASURE distance OF Lower",
        "VALIDATE symmetry AXIS bad",
        "FIND intersections BETWEEN a AND b FROM frame 12 TO 1",
        "SELECT vertices WHERE z > 1e999",
    ] {
        assert!(aether_geometry::ir::parse_query(q).is_err());
    }
    let metric = e.call_tool(
        "geometry.query",
        &json!({"query":"MEASURE volume OF Lower"}),
    )?;
    let cmd = &aether_python::parse_safe_bpy_script(
        "bpy.ops.mesh.primitive_cube_add(size=2.5, location=(1,-2,3))",
    )?[0];
    e.call_tool(
        "operator.execute",
        &json!({"idname":cmd.operator_id,"params":cmd.kwargs}),
    )?;
    for s in [
        "import os",
        "import sys",
        "eval('1')",
        "exec('1')",
        "open('x')",
        "import socket",
        "bpy.ops.text.run_script()",
        "bpy.ops.a.b(x=1,x=2)",
    ] {
        assert!(aether_python::parse_safe_bpy_script(s).is_err());
    }
    let cube = e.call_tool("geometry.get_bounds", &json!({"object":"Cube"}))?;
    let mesh = Mesh::new(
        "Pentagon",
        vec![
            [0., 0., 0.],
            [2., 0., 0.],
            [3., 1., 0.],
            [1., 2., 0.],
            [0., 1., 0.],
        ],
        vec![Face {
            vertices: vec![0, 1, 2, 3, 4],
            material_index: 0,
            smooth: false,
        }],
    );
    fs::write(
        dir.join("poly.fbx"),
        aether_io::export_fbx_ascii_string(&[("Pentagon", &mesh)]),
    )?;
    // Eight stereo frames of PCM boundary values for codec conformance.
    let pcm = aether_audio::AudioBuffer {
        sample_rate: 8000,
        channels: 2,
        samples: vec![
            0., 0., 0., 0., 1., -1., 1., -1., 0.5, 0., 0., -0.5, 0.25, 0.25, 0.25, 0.25,
        ],
    };
    fs::write(dir.join("pcm.wav"), pcm.to_wav_pcm16())?;
    let blend = dir.join("bevel.blend");
    let before = run_bridge_command(
        &e.bridge,
        None,
        "create_demo_cube_bevel",
        &json!({"size":2.,"bevel_width":0.2,"bevel_segments":1,"save_blend":blend}),
    )?;
    let after = run_bridge_command(&e.bridge, Some(&blend), "inspect_scene", &json!({}))?;
    assert_eq!(to_vec(&before.objects)?, to_vec(&after.objects)?);
    println!(
        "{}",
        json!({"history":history,"ids":ids(&undo),"next":next,"bytes":initial.len(),"moved":moved.semantics,"matches":matches,"metric":metric["result"]["data"],"cube":cube["data"],"pcm":pcm.lipsync_rms_per_frame(4000.,1,5),"bridge":after})
    );
    Ok(())
}
