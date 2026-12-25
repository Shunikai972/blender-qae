# AETHER · Validation de la vague 141

## Datablocks `.blend` v5 autonomes sans gabarit : `World`, `Curve` et `MetaBall` (`2/2 PASS`)

- **Code** : `crates/aether_dna/src/writer/scene_ext141.rs`, ré-exporté dans `crates/aether_dna/src/writer.rs` (`export_ext141_blend`), `crates/aether_dna/examples/scene141.rs`, `tests/differential/verify_wave141.py`.
- **Tests Cargo** : `cargo test -p aether_dna --quiet` → **`8/8 PASS`** (`0` erreur, `0` avertissement).
- **Résultats différentiels (`mapping/wave141_parity_report.json` — `2/2 PASS`, brut & Zstd ouverts en direct par Blender 5.2.2 LTS)** :
  - `World` `AetherWorld` : `horizon_rgb = [0.15, 0.35, 0.75]` (`err < 1e-6`).
  - `Curve` `PathCurve` (`OB_CURVES_LEGACY = 2`, `Nurb` `CU_POLY`, `BPoint[]`) : `cyclic = true`, 3 points, rayons `[1.0, 0.5, 0.25]`, `location = [0.0, 1.0, 2.0]` (`err < 1e-6`).
  - `MetaBall` `Slime` (`OB_MBALL = 5`, `MetaElem[]` `MB_BALL`) : `threshold = 0.45`, 2 métasphères (rayons `1.5`/`0.8`, raideurs `2.0`/`1.5`), `location = [-2.0, 0.0, 0.0]` (`err < 1e-6`).
