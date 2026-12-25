# AETHER · Validation des vagues 89 et 90

Référence Blender 5.2.2 LTS, tag `v5.2.2`, révision `d13f752e3b9c`. Mesures dans [wave89_parity_report.json](../mapping/wave89_parity_report.json).

## Évolutions livrées (pur Rust, `#![forbid(unsafe_code)]`)

- **`crates/aether_animation/src/lib.rs`** : `Extrapolation::{Constant, Linear, Cycle}`, `evaluate_with_extrapolation`, `NlaStrip` et `evaluate_nla_vec3` (mélange pondéré d’actions avec `scale`/`repeat`/`influence`).
- **`crates/aether_sculpt/src/lib.rs`** : extension à **15 brosses** (`Draw`, `DrawSharp`, `Inflate`, `Blob`, `Smooth`, `Grab`, `ElasticDeform`, `Flatten`, `Scrape`, `Fill`, `Clay`, `ClayStrips`, `Pinch`, `Crease`, `Mask`) avec symétrie XYZ et masques.
- **`crates/aether_cli/examples/wave89_90.rs`** & **`tests/differential/verify_wave89_90.py`**.

## Tests différentiels Blender 5.2.2 LTS (`5 / 5 PASS — 0 FAIL`)

| Contrôle | Blender 5.2.2 LTS | AETHER Rust | Écart |
|---|---:|---:|---:|
| `fcurve_linear_extrap_pre` | `-3.0` | `-3.0` | `0.0` |
| `fcurve_linear_extrap_post` | `22.0` | `22.0` | `0.0` |
| `fcurve_cycles_repeat` | `7.0` | `7.0` | `0.0` |
| `nla_strip_influence_blend` | `[7.0, 0.0, 0.0]` | `[7.0, 0.0, 0.0]` | `0.0` |
| `sculpt_11_brushes_active` | — | 11/11 brosses actives (`affected=66`, `vol>0`, `grab.top_z=1.30`, `flatten.top_z=0.866`) | — |

## Limites connues

- Les 9 nouvelles brosses (`DrawSharp`, `Blob`, `ElasticDeform`, `Scrape`, `Fill`, `Clay`, `ClayStrips`, `Pinch`, `Crease`) sont vérifiées fonctionnellement côté Rust ; leur comparaison géométrique exacte aux frappes `sculpt.brush_stroke` Blender (au-delà d’`Inflate`/`Draw`/`Mask`) reste à ajouter.
- Dans Blender 5.2.2 LTS, `nla_strip.influence` exige `use_animated_influence = True` avec image clé pour prendre effet (note de test consignée dans `verify_wave89_90.py`).
