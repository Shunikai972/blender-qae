# Validation — Vague 162

- **Opérateurs pur Rust ajoutés** : [`crates/aether_mcp/src/ops_wave162.rs`](../crates/aether_mcp/src/ops_wave162.rs) — **`48`** identifiants uniques (`file.*` 3 confinés à `repo_root`, `text.to_3d_object`, `object.*` 13, `node.*` 11, `view3d.*` 8, `nla.bake`, `paint.*` 3, `outliner.*` 5, `wm.*` 2, `grease_pencil.bake_grease_pencil_animation`). Note honnête : `object.quadriflow_remesh` appelle `apply_remesh_voxel` (`method: "voxel_remesh_fallback"`).
- **Alembic `.knots` synthétique** : test unitaire `decodes_synthetic_nurbs_knots_orders_and_weights` dans [`crates/aether_io/src/alembic_seq.rs`](../crates/aether_io/src/alembic_seq.rs) validant `.orders`, `.knots`, `w` et conversion Y-up → Z-up (documentant que Blender 5.2.2 LTS exporte `.knots` vide).
- **OpenVDB Blender 5.2.2 LTS `HalfFloat` + Blosc1** : support de `Tree_float_5_4_3_HalfFloat` (`root_bg` 4 octets `f32`, feuilles/tuiles `f16` 2 octets, `comp=4` Blosc1) dans [`crates/aether_io/src/vdb_dense.rs`](../crates/aether_io/src/vdb_dense.rs) + test `decodes_real_blender_522_smoke_vdb_density_and_velocity` sur `tests/ref_smoke_522.vdb`.
- **Tests `aether_io`** : **`50/50 PASS`** (`48` unitaires + `2` intégration, `0` échec).
- **Tests `aether_mcp --lib`** : **`24/24 PASS`** (`0` échec).
