# VALIDATION_WAVE105 — Parité live `Elastic Grab` (Kelvinlet régularisé `GRAB_TRISCALE`)

- **Blender de référence** : `5.2.2 LTS`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`
- **Date** : 2026-12-24
- **Implémentation Rust (`#![forbid(unsafe_code)]`)** :
  - `crates/aether_sculpt/src/lib.rs` : port exact de `BKE_kelvinlet_init_params` + `BKE_kelvinlet_grab_triscale` (`upstream/blender/source/blender/blenkernel/intern/kelvinlet.cc:92-118`, `brushes/elastic_deform.cc:238-239`, `elastic_deform_type = GRAB_TRISCALE`, `poisson = 0.4`, échelles `[R, 2R, 4R]`).
  - `crates/aether_cli/examples/wave105.rs` & `tests/differential/verify_wave105.py`.

## Différentiel live Blender 5.2.2 LTS (`mapping/wave105_parity_report.json`)

| Cas | Sommets | Erreur max (m) | Tolérance | Résultat |
| :--- | :--- | :--- | :--- | :--- |
| `elastic_grab_kelvinlet` | 289 | `5.47e-8` | `1e-6` | PASS |
| `elastic_grab_kelvinlet_masked` | 289 | `5.27e-8` | `1e-6` | PASS |

- Score : **`2 / 2 PASS — 0 FAIL`** (précision limite `f32`).
