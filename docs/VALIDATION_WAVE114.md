# VALIDATION_WAVE114 — Matériaux `.fbx` binaires (`DiffuseColor`, `Shininess`) & grille vectorielle OpenVDB (`Tree_vec3s_5_4_3`)

- **Date** : 2026-12-24
- **Référence** : Blender `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Implémentation Rust (`#![forbid(unsafe_code)]`)** :
  - `crates/aether_io/src/fbx_import.rs` : `FbxMaterial` (`DiffuseColor`, `Shininess`/`ShininessExponent`).
  - `crates/aether_io/src/vdb_dense.rs` : `DenseVec3Grid` + `read_dense_vec3_grid` pour grilles vectorielles `Tree_vec3s_5_4_3` (champs de vitesse Mantaflow, racines signées, brut ou ZIP). *(Ajouté et compilé sans avertissement ; test de décodage live vectoriel `.vdb` à coupler dès disponibilité d'un cache Mantaflow vectoriel.)*
- **Tests Cargo** : `cargo test -p aether_io --quiet` → **`40 / 40 PASS`** (`0` erreur, `0` avertissement).
- **Test différentiel (`tests/differential/verify_wave114.py` → `mapping/wave114_parity_report.json`)** : **`1 / 1 PASS`** :
  - `fbx_binary_material_diffuse_color` : `CrimsonMetal` attendu `[0.85, 0.25, 0.15]` vs observé `[0.85000002, 0.25, 0.15000001]`, `shininess = 42.25` (`(1 - 0.35)^2 × 100`), erreur max **`2.38e-8`**.
- **Non-régression** : `verify_wave109.py` → **`5 / 5 PASS`**.
