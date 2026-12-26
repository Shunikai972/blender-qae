# Validation — Vague 262 (`aether_sculpt` — 7 brosses Blender 5.2.2 LTS)

- Date : 2026-12-25
- Référence : Blender 5.2.2 LTS (`v5.2.2`, hash `d13f752e3b9c`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- Mode : pur Rust (`#![forbid(unsafe_code)]`), 0 avertissement.

## Fichiers ajoutés / modifiés
- `crates/aether_sculpt/src/brushes_w262.rs` (nouveau) : portage direct depuis `upstream/blender/source/blender/editors/sculpt_paint/mesh/` :
  - `apply_thumb_dab` (`brushes/thumb.cc:134-146`)
  - `apply_surface_smooth_dab` (`brushes/surface_smooth.cc` + `sculpt_smooth.cc:420-456`, HC Smooth `alpha`/`beta`/`iterations`)
  - `calc_enhance_detail_directions` & `apply_enhance_details_dab` (`brushes/enhance_details.cc:133-277`)
  - `apply_topology_rake_dab` (`brushes/bmesh_topology_rake.cc:39-126` + `sculpt_smooth.cc:351-393`)
  - `apply_topology_relax_dab` (`brushes/relax.cc:801-866` + `sculpt_smooth.cc:511-582`)
  - `apply_smooth_mask_dab` (`brushes/smooth_mask.cc:41-105`)
  - `apply_displacement_smear_dab` (`brushes/multires_displacement_smear.cc:33-144`, `Drag`/`Pinch`/`Expand`)
- `crates/aether_sculpt/src/lib.rs` : `pub mod brushes_w262;`.

## Vérification
- `cargo test -p aether_sculpt --offline --quiet` : **EXIT 0** — **27/27 PASS** (`16 + 3 + 1 + 1 + 1 + 1 + 2 + 2`, 0 échec, 0 avertissement).
- Statut : **UNIT_TESTED** (pas de test modal View3D headless dans Blender pour les strokes interactifs).
