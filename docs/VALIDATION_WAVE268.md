# Validation — Vague 268 (`aether_compositor` — `ColorCorrection` & 8 noyaux `Filter`)

- Date : 2026-12-25
- Référence : Blender 5.2.2 LTS (`v5.2.2`, hash `d13f752e3b9c`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- Mode : pur Rust (`#![forbid(unsafe_code)]`), zéro dépendance ajoutée, OpenEXR 32-bit Raw.

## Implémentations (`crates/aether_compositor/src/blender_ops_w268.rs`)
- `blender_color_correction` (`node_composite_color_correction.cc:211-302`) : zones Shadows/Midtones/Highlights + Master, `fallback_pow`, masque, `apply_rgb`.
- `blender_filter` (`node_composite_filter.cc:151-279`) : `Soft`, `SharpBox`, `SharpDiamond`, `Shadow` (clamp `>= 0`, mélange RGBA) et `Laplace`, `Sobel`, `Prewitt`, `Kirsch` (magnitude 2D `sqrt(gx² + gy²)`, alpha préservé).

## Vérification
- `cargo test -p aether_compositor --lib --offline --quiet` : **EXIT 0** — **7/7 PASS**.
- `python tests/differential/verify_wave268.py` : **EXIT 0** — **9/9 PASS, 0 FAIL** (`tol = 3e-6`).
