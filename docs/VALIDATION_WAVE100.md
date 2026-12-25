# VALIDATION_WAVE100 — Parité live `sculpt.brush_stroke` (`Draw Sharp`, `Blob`, `Crease Sharp`, `Clay`)

- **Blender de référence** : `5.2.2 LTS`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`
- **Date** : 2026-12-24
- **Implémentation Rust (`#![forbid(unsafe_code)]`)** :
  - `crates/aether_sculpt/src/lib.rs` : alignement exact sur `upstream/blender/source/blender/editors/sculpt_paint/mesh/{sculpt.cc,brushes/{draw_sharp,crease,clay}.cc}` :
    - `SculptStrokeParams::pinch_factor` (`#[serde(default = "default_pinch_factor")]`)
    - `SculptStrokeParams::{draw_sharp_dab, blob_dab, crease_dab, clay_dab}` (dont facteur `0.25f` de `sculpt.cc:2356` pour `Clay`)
    - Normales par sommet pondérées par angle de coin étendues à `DrawSharp`, `Blob`, `Crease`, `Clay`.
  - `crates/aether_cli/examples/wave100.rs` & `tests/differential/verify_wave100.py`.

## Différentiel live Blender 5.2.2 LTS (`mapping/wave100_parity_report.json`)

| Cas | Résultat | Erreur max (m) | Tolérance |
| :--- | :--- | :--- | :--- |
| `draw_sharp` | PASS | `3.73e-9` | `1e-6` |
| `draw_sharp_masked` | PASS | `3.73e-9` | `1e-6` |
| `blob` | PASS | `9.93e-9` | `1e-6` |
| `blob_masked` | PASS | `1.39e-8` | `1e-6` |
| `crease_sharp` | PASS | `7.15e-9` | `1e-6` |
| `crease_sharp_masked` | PASS | `9.54e-9` | `1e-6` |
| `clay` | PASS | `9.95e-10` | `1e-6` |
| `clay_masked` | PASS | `9.95e-10` | `1e-6` |

- Score : **`8 / 8 PASS — 0 FAIL`** (précision limite `f32`).
