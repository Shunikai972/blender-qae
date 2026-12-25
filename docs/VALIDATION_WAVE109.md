# VALIDATION_WAVE109 — Import pur Rust de squelettes, skinning et animations `.glb` et `.fbx` binaires (Blender 5.2.2 LTS)

- **Date** : 2026-12-24
- **Référence** : Blender `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Implémentation Rust (`#![forbid(unsafe_code)]`)** :
  - `crates/aether_io/src/gltf_import.rs` : support complet `skins` (`JOINTS_0` u8/u16, `WEIGHTS_0` f32, `inverseBindMatrices` `MAT4`, hiérarchie parent/enfant des joints) et `animations` (`samplers`/`channels` `translation`/`rotation`/`scale`).
  - `crates/aether_io/src/fbx_import.rs` (nouveau module) : importeur complet FBX 7.4/7.5 binaire (tableaux bruts ou compressés zlib) lisant `Geometry`, `Model` (`LimbNode`), `Deformer` (`Cluster` `Indexes`/`Weights`/`TransformLink`), `AnimationCurve` (`KeyTime`/`KeyValueFloat`), `AnimationCurveNode` et liens `Connections` (`OO`/`OP`).
  - `crates/aether_io/src/lib.rs` : réexport de `fbx_import` et des nouveaux types glTF.
- **Tests Cargo** : `cargo test -p aether_io --quiet` → **`40 / 40 PASS`** (`38 + 2`, `0` erreur, `0` avertissement).
- **Test différentiel (`tests/differential/verify_wave109.py` + `crates/aether_io/examples/wave109_io.rs`)** — `mapping/wave109_parity_report.json` : **`5 / 5 PASS`** :
  - `glb_skin_hierarchy_and_weights` : `["Root", "Tip"]`, parents `[null, 0]`, somme des poids `[1.0, 1.0]`.
  - `glb_animation_rotation_channel` : `25` clés, durée `1.000 s`, erreur quaternion **`2.98e-8`**.
  - `fbx_mesh_and_limbnode_hierarchy` : `Root → Tip`, `8` sommets.
  - `fbx_skin_clusters_and_weights` : `Root` (`8` indices, poids `7.0`) + `Tip` (`4` indices, poids `1.0`), somme totale `8.0`.
  - `fbx_animation_curve_tip_rot_x` : `25` clés, `0.0° → 60.0°`, erreur **`0.0°`**.
