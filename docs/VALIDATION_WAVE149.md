# Validation Wave 149 — `160` opérateurs headless supplémentaires (`clip.*`, `outliner.*`, `node.*`, `wm.*`, `object.*`)

- **Référence Blender** : `Blender 5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Date** : 2026-12-24
- **Périmètre** : `160` opérateurs réels en pur Rust (`#![forbid(unsafe_code)]`) dans [ops_wave149.rs](file:///<AETHER_ROOT>/crates/aether_mcp/src/ops_wave149.rs), [ops_wave149_clip.rs](file:///<AETHER_ROOT>/crates/aether_mcp/src/ops_wave149_clip.rs), [ops_wave149_outliner.rs](file:///<AETHER_ROOT>/crates/aether_mcp/src/ops_wave149_outliner.rs) (les branches sans état réel comme `node.join`/`swap_node`, `object.laplaciandeform_bind`/`make_links_*`, `clip.set_axis`/`set_plane` ont été retirées et laissées explicitement refusées).
  - `clip.*` (`43` : pistes, marqueurs, bundles→mesh, stabilisation, échelle, origin)
  - `outliner.*` (`38` : visibilité/exclusion/holdout/color_tag/link/delete collections, renommage, clipboard ID, drivers, orphans)
  - `node.*` (`28` : viewer, shortcuts, hide/preview/options, sélection liée, listes dynamiques d'items)
  - `wm.*` (`32` : context `set`/`toggle`/`cycle`/`scale`, properties, tool active, color space, stereo, previews)
  - `object.*` (`19` : `correctivesmooth_bind`, `quick_smoke`/`liquid`/`explode`/`fur`, segments dash GP, `instance_offset_*`, `multires_*`, `vertex_group_copy_to_selected`, `vertex_parent_set`, `visual_geometry_to_objects`, `modifier_convert`, `simulation_nodes_cache_delete`)
- **Audit opérateurs (`tools/audit_operators.py`)** : `routed = 2 299 / 2 499` (`92,0 %`), `described_native = 1 791` (`1 766` `IMPLEMENTED_AND_TESTED` + `25` `IMPLEMENTED_SANDBOXED_BPY`), `fully_routed_modules = 64 / 77`, `missing = 200`, `refused = 508`, `unverified = 0`.
- **Tests Cargo** : `aether_mcp` **`27/27 PASS`** (`18` lib + `9` intégration, `0` avertissement).
