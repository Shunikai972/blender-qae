# Validation Wave 201 — Grille spatiale, axes XYZ et outline de sélection `object_id` (EEVEE Next Vulkan)

- **Date** : 2026-12-25
- **Référence** : Blender 5.2.2 LTS (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **GPU** : AMD Radeon RX 6600 (Vulkan, `wgpu 24.0.5`)
- **Scope** : `crates/aether_render/src/gpu/viewport.rs` (`#![forbid(unsafe_code)]`)

## Changements

- Ajout de `VulkanViewport::render_with_eevee_stack_live_overlay(..., show_grid, show_axes, selected_object_id)` dans [viewport.rs](../crates/aether_render/src/gpu/viewport.rs), tout en conservant `render_with_eevee_stack_live` et `render_with_eevee_stack_live_ex` rétrocompatibles (`false, false, None` : zéro surcoût).
- Passe de calcul GPU `OVERLAY_WGSL` exécutée **après** la copie d'historique temporel (`sc.out_rd -> sc.hist_rd`) et réutilisant `sc.comb_out` avant `PACK_RGBA8_WGSL` :
  - **Grille monde `z = 0`** anti-aliasée par empreinte pixel analytique (pas fin `0.25`, pas majeur `1.0`, atténuation radiale), testée en profondeur contre `sc.pd_buf.w` dans les mêmes équations de projection orthographique et perspective que `vertex`.
  - **Axes XYZ** (rouge/vert/bleu, demi-axes négatifs atténués) avec découpe au plan proche (`0.12`) et interpolation hyperbolique `1/vz` en perspective, testés en profondeur.
  - **Outline de sélection `object_id`** orange (`#ff8818` halo 2 px + liseré interne 1 px) alimenté par une passe légère `ViewportMode::ObjectId` vers `sc.id_tex` (`Rgba8Unorm`) uniquement quand `selected_object_id.is_some()`.
- Correctif WGSL : mot-clé réservé `target` renommé en `sel_id`.

## Résultats exécutés

- `cargo test -p aether_render --all-features --lib -- --nocapture wave201` : **`1/1 PASS`** (`0.45 s`)
  - **`W201 EEVEE overlay 10f avg: 3.67 ms (272.4 FPS)`** (`768×432`, grille + axes + outline sélection actifs simultanément sur RX 6600).
  - Historique temporel confirmé non contaminé (`after_off == base`).
  - Outline limité strictement à l'objet `0` (`> 200 px` orange), `0 px` sur l'objet `1`, `0 px` pour `Some(999)`.
  - Occlusion de la grille et des axes derrière la boîte centrale confirmée en perspective.
- `cargo test -p aether_render --all-features --lib --quiet` : **`26/26 PASS`**, `0` avertissement (`6.25 s`).
- `cargo build --quiet -p aether_cli --features vulkan --bin aether` + `python tests/verify_viewport.py` : **`EXIT 0`** (`Vulkan OK, UV/HDRI/shadows/FaceId/WorldPos/pick_face/interactive/EEVEE-SSGI-SSR OK, deterministic reset, rejected requests`).

## Limites connues

- Test unitaire GPU (pas de nouveau rapport différentiel Blender nécessaire : overlay UI Aether natif).
- Resize dynamique `(width, height)` et gizmos de translation/rotation/échelle restent planifiés dans les vagues suivantes (G-5).
