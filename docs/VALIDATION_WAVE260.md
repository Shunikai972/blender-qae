# Validation Vague 260 — Brosses sculpt `MultiplaneScrape`, `ClayThumb` & `SnakeHook` (`A1`)

- **Référence Blender** : `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Crate** : `crates/aether_sculpt/src/brushes_w260.rs` (exposé via `pub mod brushes_w260;`, `#![forbid(unsafe_code)]`)

## Ports source Blender 5.2.2 LTS

1. **`apply_multiplane_scrape_dab`** (`editors/sculpt_paint/mesh/brushes/multiplane_scrape.cc:74-118, 554-685`) : repère local `(area_normal × grab_delta, ...)`, deux plans diédraux tournés `±angle/2` autour de `y`, distance elliptique `local.y * 2`, filtre `signed <= 0` pour `angle >= 0`.
2. **`apply_clay_thumb_dab`** (`editors/sculpt_paint/mesh/brushes/clay_thumb.cc:143-206`) : plan avant incliné `-front_angle_deg.clamp(0.0, 60.0)` autour de l'axe `x` local, projection sur le plan incliné × `bstrength * fade`.
3. **`apply_snake_hook_dab`** (`editors/sculpt_paint/mesh/brushes/snake_hook.cc:86-215`) : translation `grab_delta` + `calc_pinch_influence` radial perpendiculaire à `grab_delta` avec atténuation quadratique quand `pinch > 0`, masquage exact.

## Statut honnête & résultats

- **Niveau de validation** : **`UNIT_TESTED`** (pas de test différentiel modal `--background` `bpy.ops.sculpt.brush_stroke`, car celui-ci exige un contexte View3D interactif).
- `cargo test -p aether_sculpt --lib --quiet` : **`5/5 PASS`** (`0.00 s`, `0` avertissement).
