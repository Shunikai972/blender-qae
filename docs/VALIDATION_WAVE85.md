# AETHER · Validation de la vague 85

Référence Blender 5.2.2 LTS, tag `v5.2.2`, révision `d13f752e3b9c`. Les [mesures](../mapping/wave85_parity_report.json) et l’audit [opérateurs](../mapping/wave84_operator_audit.json) détaillent le périmètre.

## Évolutions livrées (pur Rust, `#![forbid(unsafe_code)]`)

- **`crates/aether_geometry/src/selection.rs`** : `MeshSelection` persistant (`SelectMode::{Vert,Edge,Face}`, `verts`, `edges`, `faces`, `hidden_*`, `active_*`), méthodes `select_all`, `deselect_all`, `invert`, `select_by_indices`, `select_by_bounds`, `select_by_normal`, `select_by_attribute`, `select_linked_faces` (incl. `sharpness_rad` pour `faces_select_linked_flat`), `select_sharp_edges`, `select_edge_ring`, `select_non_manifold`, `hide_selected`, `reveal_all`.
- **`crates/aether_scene/src/lib.rs`** : champ `#[serde(default)] edit_selections: BTreeMap<ObjectId, MeshSelection>` intégré aux instantanés, transactions/Undo/Redo et sérialisation JSON.
- **`crates/aether_bmesh/src/edit.rs`** : opérations topologiques préservant les UV, couleurs de sommets, groupes de sommets, clés de forme et attributs personnalisés (`POINT`/`EDGE`/`FACE`/`CORNER`) : `delete_selected` (`VERT`/`EDGE`/`FACE`/`ONLY_FACE`/`EDGE_FACE`), `duplicate_selected`, `separate_mesh` (`SELECTED`/`MATERIAL`/`LOOSE`), `split_selected`, `extrude_region_with_attrs`, `extrude_faces_individual`, `extrude_edges_individual`, `extrude_verts_individual`, `extrude_repeat`, `fill_boundary_holes`, `fill_grid_loop` (Coons bilinéaire), `delete_loose_preserve_attrs`, `dissolve_verts_selected`, `dissolve_edges_selected`, `delete_edgeloop_selected`, `edge_collapse_selected`, `edge_rotate_selected`, `bridge_selected_edge_loops`, `face_split_by_edges`, `face_make_planar_selected`, `flatten_selected`, `shade_selected`, `translate_selected_proportional`, `convex_hull_exact` (filtrage des sommets extrêmes à ≥ 3 plans linéairement indépendants) et `cleanup_non_manifold_report` (`CleanupReport`).
- **`crates/aether_mcp/src/ops_wave85.rs`** & **`crates/aether_mcp/src/lib.rs`** : 41 opérateurs `mesh.*` natifs (`mesh.delete` et `mesh.duplicate` ne délèguent plus jamais à `object.delete` / `object.duplicate` et refusent une sélection vide) + nouveaux outils MCP `mesh.select`, `mesh.proportional_move`, `mesh.cleanup_report`.
- **`tools/audit_operators.py`** : `described_native` `486 → 527`, `unverified` `234 → 202`, `refused` `1 497 → 1 488` (refus conservés sur `mesh.dupli_extrude_cursor`, `mesh.intersect`, `script.*`, `console.*`, `text.run_script`).
- **`crates/aether_cli/examples/wave85.rs`** & **`tests/differential/verify_wave85.py`**.

## Tests différentiels Blender 5.2.2 LTS (`12 / 12 PASS — 0 FAIL`)

| Contrôle | Topologie Blender / Rust | `d_area` | `d_vol` |
|---|---|---:|---:|
| `delete_face` | `8v / 12e / 5f`, `boundary=4` | `0.0` | `8.88e-16` |
| `delete_only_face` | `8v / 12e / 5f`, `boundary=4` | `0.0` | `8.88e-16` |
| `delete_vert` | `7v / 9e / 3f`, `boundary=6` | `0.0` | `0.0` |
| `duplicate_move` | `12v / 16e / 7f`, `components=2` | `0.0` | `0.0` |
| `separate_selected` | reste `8v / 5f` + séparé `4v / 1f` | `0.0` | `8.88e-16` / `0.0` |
| `split_face` | `12v / 16e / 6f`, `boundary=8`, `components=2` | `0.0` | `8.88e-16` |
| `extrude_repeat` (2×) | `16v / 28e / 14f`, `watertight=true` | `0.0` | `3.55e-15` |
| `extrude_faces_indiv` | `16v / 28e / 14f`, `watertight=true` | `0.0` | `3.55e-15` |
| `fill_holes` | `8v / 12e / 6f`, `watertight=true` | `0.0` | `8.88e-16` |
| `fill_grid` (span=2) | `9v / 12e / 4f`, `boundary=8` | `0.0` | `0.0` |
| `convex_hull` | `8v`, aire `40.0`, volume `16.0` | `0.0` | `0.0` |
| `selections` | `sharp_edges=12`, `linked_flat=1`, `edge_ring=4` | — | — |

## Limites connues

- `mesh.dupli_extrude_cursor` et `mesh.intersect` restent explicitement refusés (`UNSUPPORTED`).
- `extrude_region_with_attrs` préserve les UV existantes et copie les attributs `POINT`/`FACE`, mais la projection UV automatique sur les quads latéraux nouvellement créés n'est pas encore alignée sur la couture Blender.
- `mesh.edge_rotate` traite les paires de triangles ; la rotation sur paires de quads arbitraires reste à étendre.
