# Validation Wave 204 — OpenVDB Sparse GPU V2 (Trilinéaire affine + Raymarch volumétrique éclairé HG & ombres)

- **Date** : 2026-12-25
- **Référence** : Blender 5.2.2 LTS (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, `openvdb` natif dans un répertoire temporaire unique à chaque exécution)
- **GPU** : AMD Radeon RX 6600 (Vulkan, `wgpu 24.0.5`)
- **Scope** : [sparse_vdb.rs](../crates/aether_render/src/gpu/sparse_vdb.rs) (`#![forbid(unsafe_code)]`), [wave204_sparse_vdb_v2.rs](../crates/aether_render/examples/wave204_sparse_vdb_v2.rs), [verify_wave204.py](../tests/differential/verify_wave204.py)

## Implémentation

- **`sample_sparse_vdb_trilinear_world_gpu`** (mode `2` dans `SPARSE_QUERY_WGSL`) : interpolation trilinéaire sur les 8 coins signés `i32` autour de `floor(world * world_to_index)` directement sur la table de hachage 3D sparse (zéro expansion dense `side³`), préservant les valeurs brutes inactives hors fond dans `.xyz` et retournant la fraction active trilinéaire dans `.w`.
- **`render_sparse_vdb_lit_volume_gpu`** (`SPARSE_LIT_RAYMARCH_WGSL`) : raymarch volumétrique éclairé à simple diffusion directe sur la grille sparse avec :
  - Densité trilinéaire sparse (les tuiles/voxels inactifs contribuent `0.0`).
  - Phase d'anisotropie Henyey-Greenstein `g ∈ [-0.95, 0.95]`.
  - Marche d'auto-ombrage solaire directionnelle directement dans l'arbre sparse.
  - Extinction de Beer-Lambert + émission + moyenne de transmittance exacte `(trans.x + trans.y + trans.z) / 3.0`.
- Note précision : à `|x| = 1 000 000.25`, la conversion affine monde→index en `f32` introduit une borne ULP physique de `0.0625` (mesurée `0.015716`). Le mode `i32` exact (`W199`) reste à `0.0`.

## Résultats (`mapping/wave204_parity_report.json`)

- **`python tests/differential/verify_wave204.py` : `6/6 PASS`** (`gpu_bytes = 397 632`, `hg_ratio = 33.68`)

| Test | Erreur max | Tolérance | Notes |
| --- | ---: | ---: | --- |
| `trilinear_near_vs_a4_cpu` | **`2.38e-6`** | `5e-6` | Frontières feuille/tuile, coords négatives, inactive hors fond |
| `trilinear_near_vs_blender_openvdb` | **`2.38e-6`** | `5e-6` | Exact face à `openvdb` Blender 5.2.2 LTS |
| `trilinear_far_coord_f32_ulp` | **`0.015716`** | `0.0625` | ULP `f32` justifié à `x = -1 000 000.25` |
| `lit_sparse_hg_anisotropy` | **`0.0`** | `0.0` | Ratio avant/arrière `33.68` (`g = +0.6`) |
| `lit_sparse_self_shadow_attenuation` | **`0.0`** | `0.0` | `shad = 0.1975` < `noshad = 1.5275` |
| `lit_sparse_inactive_tile_ignored` | **`0.0`** | `0.0` | `[0.0, 0.0, 0.0, 1.0]` bit-exact |
