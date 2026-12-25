# VALIDATION_WAVE101 — `.blend` autonome sans gabarit : `ShaderNodeTree`, `bConstraint`, `bPose`/`bPoseChannel`, `NlaTrack`/`NlaStrip`

- **Blender de référence** : `5.2.2 LTS`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`
- **Date** : 2026-12-24
- **Implémentation Rust (`#![forbid(unsafe_code)]`)** :
  - `crates/aether_dna/src/writer/scene_ext101.rs` : génération pure Rust sans fichier `.blend` gabarit :
    - `Material.nodetree` → `bNodeTree` (`ShaderNodeTree`) avec `ShaderNodeBsdfPrincipled` (`Base Color`, `Metallic`, `Roughness`) relié via `bNodeLink` à `ShaderNodeOutputMaterial`.
    - `Object.constraints` → `bConstraint` / `bLocLimitConstraint` (`CONSTRAINT_TYPE_LOCLIMIT = 6`, évaluation active dans Blender).
    - `OB_ARMATURE.pose` → `bPose` + `bPoseChannel` (`loc`, `eul`, `size`, `rotmode`, `chan_mat`, `pose_mat`, `constinv`).
    - `AnimData.nla_tracks` → `NlaTrack` + `NlaStrip` référençant une `bAction` en couches/slots 5.2.2 (`action_slot_handle`, `action_slot_name`).
  - `crates/aether_dna/src/writer/scene_full.rs`, `scene_rig_anim.rs`, `examples/scene101.rs`.

## Round-trip Blender 5.2.2 LTS (`mapping/wave101_parity_report.json`)

- `tests/differential/verify_wave101.py` : **`2 / 2 PASS — 0 FAIL`** (`ext101_raw.blend` et `ext101_zstd.blend`).
- Pour chaque variante : `nodetree: true`, `constraint: true` (`Hero` clampé de `z=-2.0` → `z=0.5`), `pose: true` (`Root.loc.y=0.5`, `Arm.rot.x=0.25`), `nla: true` (`BaseTrack` → `SlideStrip` → `SlideX`), `rust_reread: true` (`BlendFile::open` sur le fichier re-sauvé par Blender).
- Non-régression : `verify_wave87.py` **`2 / 2 PASS`**, `verify_wave99.py` **`2 / 2 PASS`**.
