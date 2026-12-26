# Validation Wave 217 — Quads planaires de gizmo (`YZ`/`XZ`/`XY`) & overlay silhouettes/arêtes (`viewport.rs`)

- **API rétrocompatible** : ajout de `GizmoHandle::{X, Y, Z, YZ, XZ, XY}`, `OverlayOptions { show_planes, show_creases, active_plane }`, `pick_gizmo_handle_with_kind` et `render_with_eevee_stack_live_ex2` dans [viewport.rs](../crates/aether_render/src/gpu/viewport.rs) (**0 octet VRAM ajouté**, réutilisation de `gizmo_state.zw` dans les `80` octets d'`overlay_uniforms`).
- **Rendu GPU (`OVERLAY_WGSL`)** :
  - Quads planaires translucides `YZ`/`XZ`/`XY` sur `[0.28..0.52] * scale` avec bordure nette, tri profondeur commun et surbrillance or (`sample_gizmo_plane`, zéro boucle ni tableau dynamique).
  - Overlay silhouettes/arêtes par discontinuité 4-voisins de `pd_buf.w` (`show_creases`), sans passe de rendu supplémentaire ni pollution de l'historique temporel.
- **Vérification** :
  - `cargo test -p aether_render --all-features --lib wave217_planar_gizmo_and_crease_overlay -- --nocapture` : **`PASS` (`0,64 s`)**, picking exact ortho+perspective sur `YZ`/`XZ`/`XY`, historique temporel propre, **`4,41 ms` (`226,8 FPS`)** moyenne 10 frames sur AMD Radeon RX 6600 (pile EEVEE + SSGI + SSR + grille + axes + outline + gizmo + quads planaires + arêtes).
  - `cargo test -p aether_render --all-features --lib --quiet` : **`32/32 PASS` (`8,01 s`, `0` avertissement)**.
