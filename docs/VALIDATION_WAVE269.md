# Validation — Vague 269 (`aether_compositor` — `Despeckle`, `AlphaCrop`, `DilateErode`, `Translate`, `Normal`)

- Date : 2026-12-25
- Référence : Blender 5.2.2 LTS (`v5.2.2`, hash `d13f752e3b9c`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- Mode : pur Rust (`#![forbid(unsafe_code)]`), zéro dépendance ajoutée, OpenEXR 32-bit Raw.

## Implémentations (`crates/aether_compositor/src/blender_ops_w269.rs`)
- `blender_despeckle` (`node_composite_despeckle.cc:104-177`) : noyau distance inverse `1/sqrt(2)` et comparaison contre couleur pondérée `p * weight` identique à Blender 5.2.2 LTS.
- `blender_alpha_crop` (`node_composite_crop.cc:124-142`).
- `blender_dilate_erode_step` (`node_composite_dilate_erode.cc`, filtre morphologique séparable `Steps` sur masque scalaire luminance Rec.709).
- `blender_translate_nearest` (`node_composite_translate.cc`, modes `Clip`, `Repeat`, `Extend`).
- `blender_normal` (`node_composite_normal.cc:37`).

## Vérification
- `cargo test -p aether_compositor --lib --offline --quiet` : **EXIT 0** — **8/8 PASS**.
- `python tests/differential/verify_wave269.py` : **EXIT 0** — **8/8 PASS, 0 FAIL** (`tol = 3e-6`).
