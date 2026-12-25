# Validation Wave 145 — Opérateurs engine-backed (`+36`) & clôture d'audit

- **Référence Blender** : `Blender 5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Date** : 2026-12-24
- **Périmètre** : `36` opérateurs headless supplémentaires en pur Rust (`#![forbid(unsafe_code)]`) dans `crates/aether_mcp/src/ops_wave145.rs` (`object.*` `15` incl. `data_transfer`, `surfacedeform_bind`, `hook_*`, `paths_*`, `lattice_add_to_selected`, `track_*`, `hide_collection`; `grease_pencil.*` `8` incl. `interpolate`, `outline`, `extrude`, `dissolve`, `snap_to_*`; `paint.weight_from_bones`; `sequencer.mask_strip_add`, `select_more/less`; `graph.paste`, `select_all/linked`; `nla.previewrange_set`; `view3d.snap_*` `5`; `scene.view_layer_add_used_lightgroups`).
  - Note : décompte exact de `WAVE145_OPERATORS` : `37` entrées uniques (15 `object.*` + 8 `grease_pencil.*` + 1 `paint.*` + 3 `sequencer.*` + 3 `graph.*` + 1 `nla.*` + 5 `view3d.*` + 1 `scene.*` = `37` !).
- **Audit opérateurs (`tools/audit_operators.py`)** : `described_native = 1549 / 2499`, `refused = 668`, `missing = 282`, `unverified = 0`.
- **Test GPU Vulkan multi-images** : `aether_render --all-features` **`15/15 PASS`**, incluant `gpu::pathtrace::tree::tests::multi_image_per_object_renders_on_vulkan` exécuté sur **AMD Radeon RX 6600** (mélange effectif des deux textures distinctes rouge + bleu via `AddShader` sur le même objet : albédo `[0.5, 0.0, 0.5]`).
- **Résultats différentiels** (`mapping/wave145_parity_report.json`) : **3/3 PASS**
  - `view3d_snap_selected_to_grid_and_cursor` : erreur max `0.0` (`[1, -3, 1]`)
  - `gp_interpolate_midpoint_frame3` : erreur max `0.0` (`[0, 2, 0]`)
  - `data_transfer_and_surfacedeform_bind_counts` : exact (`dt_verts=8`, `sd_bound=8`, `bone_groups=1`)
- **Tests Cargo** : `aether_mcp` **`24/24 PASS`** (`15` lib + `9` intégration, `0` avertissement).
