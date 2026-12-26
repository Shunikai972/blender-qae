# Validation Vague 254 — `ShaderNodeRaycast` (`svm/raycast.h:24-188`)

- **Référence Blender** : `5.2.2 LTS` (commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, `use_adaptive_sampling = False`, EXR `OPEN_EXR` 32 bits `Raw`, filtre `BOX 1.0`).
- **Crates** : `aether_materials` (`4/4` lib) + `aether_render` (`36/36` lib, `#![forbid(unsafe_code)]`, Vulkan / `wgpu 24.0.5`, AMD Radeon RX 6600).
- **Rapport JSON** : [wave254_parity_report.json](../mapping/wave254_parity_report.json)
- **Harness** : [wave254_raycast.rs](../crates/aether_render/examples/wave254_raycast.rs), [verify_wave254.py](../tests/differential/verify_wave254.py)

## Implémentation réelle

- Variante additive non cassante `ShaderNodeKind::Raycast { distance: f32, only_local: bool }` dans [shader_graph.rs](../crates/aether_materials/src/shader_graph.rs) (aucun crate Codex ne matche `ShaderNodeKind`, aucune variante existante modifiée ; repli miss CPU explicite faute de BVH scène).
- Helper `RAYCAST_WGSL` (`raycast_cycles_eval`) injecté à la demande dans [tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs) et [pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs) :
  - Réutilise `trace_scene` et `trace_scene_local`, décalage anti-auto-intersection quand `Position == world` (`raycast.h:52`), 5 sorties Cycles (`Output` : `0 = Is Hit`, `1 = Is Self Hit`, `2 = Hit Distance`, `3 = Hit Position`, `4 = Hit Normal`).
- Note de référence Blender : caméra placée à `(0.3, 0.15)` hors de la couture diagonale de `primitive_plane_add` (même auto-intersection `tmin=0.0` que W244 `AO`), et `Hit Normal` remappé `[-1, 1] → [0, 1]` via `MapRange` vectoriel des deux côtés.

## Résultats (`7/7 PASS`, tolérance `5e-3`)

| Cas | Aether | Blender 5.2.2 LTS | `max_abs` | Statut |
|---|---:|---:|---:|---|
| `raycast_is_hit` | `[1.0, 1.0, 1.0]` | `[1.0, 1.0, 1.0]` | **`0.000000`** | PASS |
| `raycast_is_self_hit_ext` | `[0.0, 0.0, 0.0]` | `[0.0, 0.0, 0.0]` | **`0.000000`** | PASS |
| `raycast_miss_returns_dist` | `[1.2, 1.2, 1.2]` | `[1.2, 1.2, 1.2]` | **`0.000000`** | PASS |
| `raycast_only_local_miss` | `[0.0, 0.0, 0.0]` | `[0.0, 0.0, 0.0]` | **`0.000000`** | PASS |
| `raycast_hit_distance` | `[2.054599, 2.054599, 2.054599]` | `[2.054596, 2.054596, 2.054596]` | **`0.000003`** | PASS |
| `raycast_hit_position` | `[0.299994, 0.150011, 2.054599]` | `[0.299998, 0.150002, 2.054596]` | **`0.000009`** | PASS |
| `raycast_hit_normal` | `[0.5, 0.67101, 0.030154]` | `[0.5, 0.67101, 0.030154]` | **`0.000000`** | PASS |
