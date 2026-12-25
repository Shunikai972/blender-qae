# VALIDATION_WAVE116 — `GreasePencil v3` autonome sans gabarit (`BLENDER17-01v0502`, brut & Zstd)

- **Date** : 2026-12-24
- **Référence** : Blender `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Implémentation Rust (`#![forbid(unsafe_code)]`)** :
  - `crates/aether_dna/src/writer/scene_ext110.rs` : `BlendGreasePencilSpec<'a>` + `emit_grease_pencil` (`ID` `"GP"`, `OB_GREASE_PENCIL = 30`, `GreasePencilLayerTreeGroup`, `GreasePencilLayer`, `GreasePencilFrame`, `GreasePencilDrawing`, `CurvesGeometry` avec `position`/`curve_type=POLY`/`radius` via `AttributeStorage`).
  - `crates/aether_dna/src/writer/scene_full.rs`, `writer.rs`, `lib.rs` : intégration dans `BlendFullScene.grease_pencils`.
  - Exemples mis à jour (`scene87`, `scene99`, `scene101`, `scene110`) + nouveau `crates/aether_dna/examples/scene116.rs`.
- **Résultats (`tests/differential/verify_wave116.py` → `mapping/wave116_parity_report.json`) : `2 / 2 PASS`** :
  - `gp116_raw.blend` : `type = GREASEPENCIL`, `layer = InkLines`, `frame = 1`, `max_pos_err = 0.0`, `max_rad_err = 1.79e-9`.
  - `gp116_zstd.blend` : `type = GREASEPENCIL`, `layer = InkLines`, `frame = 1`, `max_pos_err = 0.0`, `max_rad_err = 1.79e-9`.
- **Tests Cargo** : `cargo test -p aether_dna --quiet` → **`7 / 7 PASS`** (`0` erreur, `0` avertissement).
- **Non-régressions** : `verify_wave110.py` **`2/2 PASS`**, `verify_wave87.py` **`2/2 PASS`**.
