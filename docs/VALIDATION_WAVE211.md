# Validation — Wave 211 (OpenVDB Sparse GPU V3 — Ombres BVH + Composition profondeur)

> **Date** : 2026-12-25 · **Référence** : Blender `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, `openvdb` réel) · **GPU** : AMD Radeon RX 6600 (Vulkan, `wgpu 24.0.5`) · `#![forbid(unsafe_code)]`.

## 1. Livrables

- [sparse_vdb.rs](../crates/aether_render/src/gpu/sparse_vdb.rs) :
  - `render_sparse_vdb_mesh_shadowed_gpu(vdb, cfg, occluders, bg_rgb, bg_depth)` (`SPARSE_MESH_COMPOSITE_WGSL`, **7 storage buffers ≤ limite WebGPU 8**, zéro expansion `side³`, texture fond `Rgba32Float`).
  - `build_occ_bvh` léger (nœuds 32 o / triangles 48 o) permettant :
    - le découpage exact du raymarch contre `bg_depth` (ou distance BVH directe des `occluders`),
    - le lancer de rayons d'ombre solaires BVH depuis l'intérieur du volume sparse (vraies ombres volumétriques de solides),
    - la composition Beer-Lambert exacte `rad + trans * bg_rgb`.
- [wave211_sparse_vdb_mesh_composite.rs](../crates/aether_render/examples/wave211_sparse_vdb_mesh_composite.rs), [verify_wave211.py](../tests/differential/verify_wave211.py), [wave211_parity_report.json](../mapping/wave211_parity_report.json).

## 2. Résultats vérifiés (`gpu_bytes = 372`)

`python tests/differential/verify_wave211.py` : **`6/6 PASS`** :

| Test | `max_err` | Tolérance | Statut |
| --- | ---: | ---: | --- |
| `sparse_v3_matches_v2_empty_occluders` | **`0.0`** | `1e-6` | PASS |
| `sparse_v3_beer_lambert_center_ray` (`0.22313` vs `0.201897` analytique) | `0.021233` | `0.03` | PASS |
| `sparse_v3_bvh_sun_shadow_blocks_light` (`lit = 0.111443`, `shadow = 0.0`) | **`0.0`** | `1e-6` | PASS |
| `sparse_v3_depth_composite_behind_plume` (HDR+AOV `pathtrace` + plume) | **`0.0`** | `1e-5` | PASS |
| `sparse_v3_foreground_mesh_occludes_plume` (`trans = 1.0`, `rgb == fg`) | **`0.0`** | `1e-6` | PASS |
| `sparse_v3_rejects_mismatched_bg_buffers` | **`0.0`** | `0.0` | PASS |
