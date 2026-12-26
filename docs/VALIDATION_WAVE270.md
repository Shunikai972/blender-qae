# Validation — Vague 270 (`aether_nodes` — `BlurAttribute`, `FieldAverage`, `FieldMinAndMax`, `FieldVariance`, `AccumulateField`)

- Date : 2026-12-25
- Référence : Blender 5.2.2 LTS (`v5.2.2`, hash `d13f752e3b9c`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- Mode : pur Rust (`#![forbid(unsafe_code)]`), évaluation directe contre de vrais modificateurs Geometry Nodes Blender.

## Implémentations (`crates/aether_nodes/src/field_stats_w270.rs`)
Portées directement depuis `upstream/blender/source/blender/nodes/geometry/nodes/` :
- `blur_float_attribute_point` (`node_geo_blur_attribute.cc:249-254` — formule exacte `DefaultMixer`: `(self + w * sum_nbrs) / (1 + w * deg)`).
- `field_average_grouped` (`node_geo_field_average.cc`, `Mean` + `Median` avec `Group ID`).
- `field_min_max_grouped` (`node_geo_field_min_and_max.cc`).
- `field_variance_grouped` (`node_geo_field_variance.cc`, diviseur population `N` : `Standard Deviation` + `Variance`).
- `accumulate_field_grouped` (`node_geo_accumulate_field.cc`, `Leading` / `Trailing` / `Total`).

## Vérification
- `cargo test -p aether_nodes --lib --offline --quiet` : **EXIT 0** — **11/11 PASS**.
- `python tests/differential/verify_wave270.py` : **EXIT 0** — **10/10 PASS, 0 FAIL** (`tol = 1e-5`, 8 mesures à **`0.0`**).
