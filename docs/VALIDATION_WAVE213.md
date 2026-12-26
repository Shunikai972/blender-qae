# Validation Wave 213 — Gizmos 3D `Translate`, `Rotate` et `Scale` (`viewport.rs`)

- **API rétrocompatible** : ajout de `GizmoKind::{Translate, Rotate, Scale}`, `pick_gizmo_axis_with_kind` et `render_with_eevee_stack_live_gizmo_kind` dans [viewport.rs](../crates/aether_render/src/gpu/viewport.rs) (`GizmoConfig` inchangé, **0 octet VRAM ajouté**, réutilisation de `gizmo_state.y` dans les `80` octets d'`overlay_uniforms`).
- **Rendu GPU (`OVERLAY_WGSL`)** :
  - `Translate` : flèches coniques X/Y/Z + disque pivot + surbrillance or axe actif.
  - `Rotate` : 3 grands cercles analytiques exacts par intersection rayon-plan (`eval_ray_world`, `ring_hit_pt`, `sample_gizmo_ring_fast`), zéro boucle ni tableau dynamique (contournement AMDVLK du `0xc0000005` rencontré sur la version `3×48` segments).
  - `Scale` : tiges X/Y/Z + poignées cubes SDF projetées (`sample_gizmo_scale`).
- **Vérification** :
  - `cargo test -p aether_render --all-features --lib wave213_gizmo_rotate_and_scale_modes -- --nocapture` : **`PASS` (`0,65 s`)**, picking ortho+perspective exact sur X/Y/Z (`Rotate`/`Scale`/hors-zone), historique temporel non pollué, **`4,22 ms` (`236,9 FPS`)** moyenne 10 frames sur AMD Radeon RX 6600 (pile EEVEE + SSGI + SSR + grille + axes + outline + gizmo `Rotate`).
  - `cargo test -p aether_render --all-features --lib --quiet` : **`31/31 PASS` (`8,05 s`, `0` avertissement)**.
