# Validation Wave 234 — Ciel physique **Hosek-Wilkie** pur Rust (`sky_hosek.rs`)

> Date : **2026-12-25** · Référence : **Blender 5.2.2 LTS** (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`) · GPU : **AMD Radeon RX 6600** (Vulkan, `wgpu 24.0.5`).
> Code source de référence : `upstream/blender/intern/sky/source/sky_hosek.cpp` + `sky_hosek_data.h` (BSD-3-Clause) et `kernel/svm/sky.h:83-131`.

## 1. Implémentation

- [crates/aether_render/src/sky_hosek.rs](../crates/aether_render/src/sky_hosek.rs) + [sky_hosek_data.rs](../crates/aether_render/src/sky_hosek_data.rs) (`#![forbid(unsafe_code)]`, tables `datasetXYZ1..3` / `datasetXYZRad1..3` extraites verbatim, `59 102` octets) :
  - `HosekSkyState::from_sun_dir(sun_dir, turbidity, ground_albedo)`, `eval_rgb(dir)` (facteur `TAU / 683.0` + matrice `XYZ -> Linear Rec.709 D65`, sans normalisation de `dir`) et `bake_equirect(w, h)` pour importance sampling HDRI CDF MIS.
- Exposé via `pub mod sky_hosek;` dans [crates/aether_render/src/lib.rs](../crates/aether_render/src/lib.rs).
- Banc différentiel : [wave234_sky_hosek.rs](../crates/aether_render/examples/wave234_sky_hosek.rs), [verify_wave234.py](../tests/differential/verify_wave234.py), [wave234_parity_report.json](../mapping/wave234_parity_report.json).

## 2. Résultats différentiels vs Blender 5.2.2 LTS (OpenEXR 32 bits, `tol = 5e-4`)

| Cas | AETHER | Blender 5.2.2 LTS | Erreur max | Statut |
| --- | --- | --- | --- | --- |
| `hosek_zenith_t22` | `[0.02129, 0.039058, 0.084255]` | `[0.02129, 0.039058, 0.084255]` | **`0.0`** | PASS |
| `hosek_near_sun_t22` | `[0.0916, 0.120273, 0.163185]` | `[0.0916, 0.120273, 0.163185]` | **`0.0`** | PASS |
| `hosek_horizon_t22` | `[0.088115, 0.145253, 0.221524]` | `[0.088114, 0.145253, 0.221524]` | **`0.0`** | PASS |
| `hosek_opposite_t55` | `[0.049401, 0.085064, 0.144328]` | `[0.0494, 0.085064, 0.144328]` | **`0.0`** | PASS |
| `hosek_low_sun_horizon` | `[0.432912, 0.394154, 0.274285]` | `[0.432912, 0.394153, 0.274285]` | **`0.0`** | PASS |
| `hosek_bake_finite_ok` | `[1, 1, 1]` | `[1.0, 1.0, 1.0]` | **`0.0`** | PASS |

**Total W234 : `6/6 PASS` (`6/6` à `0.0`!), `0` échec** (`EXIT 0`).
- `cargo test -p aether_render --all-features --lib --quiet` : **`34/34 PASS`, `0` avertissement** (`8,17 s`).
- Recomptage exact sur disque (`mapping/*parity_report*.json`, hors `codex_*`) : **`130` rapports, `800/800 PASS`, `0` échec**.
- Cumul des nœuds/modes Cycles (`W206–W234`) : **`209/209 PASS`**.
