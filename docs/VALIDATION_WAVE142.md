# Validation Wave 142 — Opérateurs headless `object.*`, `image.*`, `paint.*`, `node.*`

- **Référence Blender** : `Blender 5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Date** : 2026-12-24
- **Périmètre** : `90` opérateurs strictement réels en pur Rust (`#![forbid(unsafe_code)]`) : `49 object.*`, `19 image.*`, `16 paint.*`, `6 node.*` (zéro stub, zéro catch-all). `object.make_local` / `object.unlink_data` et `9 node.add_*` sans `NodeKind` dédié ont été volontairement laissés refusés.
- **Améliorations majeures** :
  - `object.transforms_to_deltas` accumule réellement `delta_transforms` ; `object.parent_inverse_apply` bake la transformation parente.
  - `object.vertex_group_mirror` (miroir X par proximité géométrique + inversion `.L`/`.R`), `object.vertex_group_smooth` (Laplacien par arêtes `TopologyGraph`), `object.vertex_group_remove_from` (ciblé par groupe/sommets), `object.shape_key_transfer` (copie exacte ou plus proche voisin).
  - `object.lightprobe_cache_bake` (bounds/centroïde réels de la scène évaluée) et `object.ocean_bake` (`apply_ocean_gerstner` multi-images).
  - `image.tile_fill` (tampon UDIM réel), `image.render_border` (`xmin/xmax/ymin/ymax`), `paint.vertex_color_hsv` (conversion RGB↔HSV↔RGB complète), `paint.vertex_color_smooth` (Laplacien topologique), `paint.vertex_color_dirt` (concavité par normale), `paint.vert_select_less`/`face_select_less` (réduction topologique).
  - `node.clipboard_copy`/`paste` (clonage réel de `aether_nodes::Node`), `node.mute_toggle` (bascule effective), `node.links_mute` (stash/restore des liens).
  - Retrait de `8` IDs promus de `WAVE98_REFUSED_OPERATORS` (`12 → 4`).
- **Résultats différentiels** (`mapping/wave142_parity_report.json`) : **5/5 PASS**
  - `object_transforms_to_deltas_loc` : erreur max `0.0` (tol `1e-6`)
  - `object_vertex_group_limit_total` : erreur max `2.38e-8` (tol `1e-5`)
  - `object_vertex_group_levels` : erreur max `9.30e-8` (tol `1e-5`)
  - `image_invert_rgba` (tampon float32 `float_buffer=True`) : erreur max `2.98e-8` (tol `1e-6`)
  - `object_voxel_remesh_2m_cube_bounds` : erreur max `0.0` (`[2, 2, 2]`, `56` sommets Surface Nets vs `152` OpenVDB)
- **Tests Cargo** : `aether_mcp` lib `14/14` + `wave98_all_families` `1/1` (0 avertissement).
