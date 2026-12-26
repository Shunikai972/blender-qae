# Validation — Vague 267 (`aether_compositor` — parité compositeur Blender 5.2.2 LTS lot 2)

- Date : 2026-12-25
- Référence : Blender 5.2.2 LTS (`v5.2.2`, hash `d13f752e3b9c`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- Mode : pur Rust (`#![forbid(unsafe_code)]`), zéro dépendance ajoutée, rendu OpenEXR 32-bit Raw dans Blender.

## Implémentations (`crates/aether_compositor/src/blender_ops_w267.rs`)
Portées directement depuis `upstream/blender/source/blender/nodes/composite/nodes/` :
- `blender_box_mask` (`node_composite_box_mask.cc:68-103`, `Add`/`Subtract`/`Multiply`/`Not`, rotation + aspect ratio)
- `blender_ellipse_mask` (`node_composite_ellipse_mask.cc:66-101`)
- `blender_pixelate` (`node_composite_pixelate.cc:80-105`, moyenne de bloc avec bords partiels)
- `blender_split` (`node_composite_split.cc:90-108`)
- `blender_switch`, `blender_separate_color_channel`, `blender_combine_color`, `blender_crop`
- `blender_luma_matte` (corrigé : `Image` multiplie les 4 canaux `RGBA * m` avec `m = alpha.min(p[3])`).

## Vérification
- `cargo test -p aether_compositor --lib --offline --quiet` : **EXIT 0** — **6/6 PASS**.
- `python tests/differential/verify_wave267.py` : **EXIT 0** — **11/11 PASS, 0 FAIL** (`tol = 2e-6`).
