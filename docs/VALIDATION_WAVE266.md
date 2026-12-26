# Validation — Vague 266 (`aether_compositor` — parité compositeur Blender 5.2.2 LTS lot 1)

- Date : 2026-12-25
- Référence : Blender 5.2.2 LTS (`v5.2.2`, hash `d13f752e3b9c`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- Mode : pur Rust (`#![forbid(unsafe_code)]`), zéro dépendance ajoutée, rendu OpenEXR 32-bit Raw dans Blender.

## Corrections & ajouts
- **`crates/aether_compositor/src/blender_ops_w266.rs`** (nouveau) : portage direct depuis `upstream/blender/source/blender/nodes/composite/nodes/` :
  - `rgb_to_hsv`, `hsv_to_rgb`, `blender_hue_sat` (`CompositorNodeHueSat` : remplace l'ancienne formule factice `(0.9 + 0.1 * cos(h))` dans `CompNodeKind::HueSat` de `crates/aether_compositor/src/lib.rs`).
  - `blender_color_balance_lgg` (`node_composite_color_balance.cc:236-254`).
  - `blender_color_balance_cdl` (`node_composite_color_balance.cc:256-274`, incluant `Base Offset` négatif).
  - `blender_gamma` (`ShaderNodeGamma` — `CompositorNodeGamma` unifié dans Blender 5.2.2 LTS).
  - `blender_posterize` (`node_composite_posterize.cc:45-48`).
  - `blender_rgb_to_bw` (`node_composite_rgb_to_bw.cc:46-49`, Rec.709).
  - `blender_flip` (`CompositorNodeFlip`).

## Vérification
- `cargo test -p aether_compositor --lib --offline --quiet` : **EXIT 0** — **5/5 PASS**.
- `python tests/differential/verify_wave266.py` : **EXIT 0** — **9/9 PASS, 0 FAIL** (`tol = 2e-6`, HDR 4×4 RGBA alpha mixte).
