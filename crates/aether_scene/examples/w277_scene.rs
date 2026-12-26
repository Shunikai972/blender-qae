#![forbid(unsafe_code)]
//! Wave 277 differential harness for `aether_scene` (`FrameDocument` keep-world parent inverse,
//! shared mesh users, and `AssetCatalogService` reload overlays) vs Blender 5.2.2 LTS.

use aether_geometry::Mesh;
use aether_math::{Mat4, Transform};
use aether_scene::asset_catalog::{AssetCatalog, AssetCatalogService};
use aether_scene::frame::{FrameDemand, FrameRuntime};
use aether_scene::frame_document::FrameDocument;
use aether_scene::Scene;

fn mat_flat(m: Mat4) -> Vec<f64> {
    m.m.iter().flat_map(|row| row.iter().copied()).collect()
}

fn mat_max_diff(a: Mat4, b: Mat4) -> f64 {
    a.m.iter()
        .flatten()
        .zip(b.m.iter().flatten())
        .map(|(x, y)| (x - y).abs())
        .fold(0.0_f64, f64::max)
}

fn eval_world(doc: &FrameDocument, id: aether_core::ObjectId) -> Mat4 {
    let mut rt = FrameRuntime::default();
    rt.evaluate_demand(&doc.scene, &doc.options, &FrameDemand::default(), 1)
        .unwrap();
    rt.matrix(id).unwrap()
}

fn main() {
    // 1. 3-level non-uniform scale + rotation keep-world reparent persistence
    let mut scene = Scene::new("W277");
    let gp = scene.add_object(
        "GP",
        Mesh::new("EmptyGP", vec![], vec![]),
        Transform {
            location: [1.5, -0.5, 2.0],
            rotation_euler: [0.3, -0.4, 0.7],
            scale: [1.8, 0.7, 1.2],
        },
    );
    let pa = scene.add_object(
        "Parent",
        Mesh::new("EmptyPA", vec![], vec![]),
        Transform {
            location: [-2.0, 1.0, 0.5],
            rotation_euler: [-0.2, 0.5, 1.1],
            scale: [0.8, 1.5, 0.6],
        },
    );
    let ch = scene.add_object(
        "Child",
        Mesh::create_box("Cube", [2.0, 2.0, 2.0]),
        Transform {
            location: [0.7, 1.3, -0.8],
            rotation_euler: [0.4, 0.1, -0.6],
            scale: [1.1, 0.9, 1.4],
        },
    );

    let mut doc = FrameDocument::new(scene);
    let ch_world_before = eval_world(&doc, ch);

    doc.reparent_keep_world(ch, Some(pa)).unwrap();
    let ch_world_after_p1 = eval_world(&doc, ch);

    doc.reparent_keep_world(ch, Some(gp)).unwrap();
    let ch_world_after_p2 = eval_world(&doc, ch);
    let ch_parent_inv_p2 = doc.options.parent_inverse.get(&ch).copied().unwrap_or(Mat4::IDENTITY);

    // Atomic save/reload roundtrip check
    let tmp_dir = std::env::temp_dir();
    let doc_path = tmp_dir.join("w277_frame_doc.json");
    doc.save_json_atomic(&doc_path).unwrap();
    let reloaded = FrameDocument::load_json_checked(&doc_path, 4 * 1024 * 1024).unwrap();
    let reload_world_delta = mat_max_diff(ch_world_after_p2, eval_world(&reloaded, ch));
    let _ = std::fs::remove_file(&doc_path);

    // Negative checks: parent cycle & bad schema version
    let cycle_rejected = {
        let mut s = doc.scene.clone();
        s.set_parent(gp, Some(ch)).is_err()
    };
    let bad_schema_rejected = {
        let mut bad = doc.clone();
        bad.schema_version = "aether.frame/9.9".into();
        bad.validate().is_err()
    };

    // 2. Shared mesh users + atomic edit propagation + single-user detach + conflict rejection
    let mut s2 = Scene::new("Shared");
    let o1 = s2.add_object("A", Mesh::create_box("Box", [1.0, 1.0, 1.0]), Transform::default());
    let o2 = s2.duplicate_object(o1, "B", true).unwrap();
    let mid = s2.objects[&o1].mesh_id;
    let mesh_users_linked = s2.mesh_users(mid);
    s2.edit_shared_mesh(mid, |m| {
        m.vertices[0][2] += 0.75;
        Ok(())
    })
    .unwrap();
    let mesh_edit_propagated_both =
        (s2.objects[&o1].source_mesh.vertices[0][2] - 0.25).abs() < 1e-12
            && (s2.objects[&o2].source_mesh.vertices[0][2] - 0.25).abs() < 1e-12;

    // Force a conflicting copy and ensure edit_shared_mesh rejects without mutation
    let mut s_conflict = s2.clone();
    s_conflict.objects.get_mut(&o2).unwrap().source_mesh.vertices[0][0] += 9.0;
    let conflict_copy_rejected = s_conflict
        .edit_shared_mesh(mid, |m| {
            m.vertices[0][1] += 1.0;
            Ok(())
        })
        .is_err();

    let new_mid = s2.make_mesh_single_user(o2).unwrap();
    let mesh_users_after_single = s2.mesh_users(mid);
    assert_ne!(mid, new_mid);

    // 3. AssetCatalog reload overlays & malformed/version cases
    let u1 = "11111111-1111-1111-1111-111111111111";
    let u2 = "22222222-2222-2222-2222-222222222222";
    let u3 = "33333333-3333-3333-3333-333333333333";
    let u4 = "00000000-0000-0000-0000-000000000001";
    let catalog_bad_versions_rejected = AssetCatalog::parse("VERSION 2\n").is_err()
        && AssetCatalog::parse("VERSION 0\n").is_err()
        && AssetCatalog::parse("VERSION 1 extra\n").is_err()
        && AssetCatalog::parse("NO_VERSION\n").is_err();
    let (_, nul_diag) =
        AssetCatalog::parse_with_diagnostics(&format!("VERSION 1\n{u1}:Props/Bad\0Name:Bad\n")).unwrap();
    let catalog_nul_rejected = nul_diag.len() == 1;

    let init = format!("VERSION 1\n{u1}:Props/Chair:Chair\n{u2}:Props/Old:Old\n{u3}:Shared/Path:First\n");
    let (mut svc, _) = AssetCatalogService::parse(&init).unwrap();
    svc.update_catalog_path(u1, "Props/ChairLocal").unwrap();
    svc.remove_subtree("Props/Old").unwrap();
    let disk = format!("VERSION 1\n{u2}:Props/Old:Old\n{u3}:Shared/Path:First\n{u4}:Shared/Path:Second\n");
    let rep = svc.reload_from_text(&disk).unwrap();
    let catalog_unsaved_deleted_preserved = rep.preserved_unsaved.contains(&u1.to_string())
        && svc.catalog.entries.get(u1).is_some_and(|e| e.path == "Props/ChairLocal");
    let catalog_tombstone_suppressed = rep.suppressed_deleted.contains(&u2.to_string())
        && !svc.catalog.entries.contains_key(u2);
    let catalog_first_loaded_kept = svc.find_by_path("Shared/Path").is_some_and(|e| e.uuid == u3);

    let out = serde_json::json!({
        "ch_world_before": mat_flat(ch_world_before),
        "ch_world_after_p1": mat_flat(ch_world_after_p1),
        "ch_world_after_p2": mat_flat(ch_world_after_p2),
        "ch_parent_inv_p2": mat_flat(ch_parent_inv_p2),
        "reload_world_delta": reload_world_delta,
        "cycle_rejected": cycle_rejected,
        "bad_schema_rejected": bad_schema_rejected,
        "mesh_users_linked": mesh_users_linked,
        "mesh_edit_propagated_both": mesh_edit_propagated_both,
        "mesh_users_after_single": mesh_users_after_single,
        "conflict_copy_rejected": conflict_copy_rejected,
        "catalog_bad_versions_rejected": catalog_bad_versions_rejected,
        "catalog_nul_rejected": catalog_nul_rejected,
        "catalog_unsaved_deleted_preserved": catalog_unsaved_deleted_preserved,
        "catalog_tombstone_suppressed": catalog_tombstone_suppressed,
        "catalog_first_loaded_kept": catalog_first_loaded_kept,
    });
    println!("{out}");
}
