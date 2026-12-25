# Validation Wave 199 (G-7 V1) — Streaming OpenVDB sparse GPU sur Vulkan

> Date : **2026-12-25** · Contrat consommé : [CODEX_GEMINI_VDB_INTERFACE_W2.md](CODEX_GEMINI_VDB_INTERFACE_W2.md) (`aether_io::vdb_dense::SparseGrid::affine_stream_view`, **zéro modification** de `aether_io`/`aether_volumes`) · Référence : Blender 5.2.2 LTS (`d13f752e3b9c`, `openvdb`) · GPU : **AMD Radeon RX 6600** (Vulkan, `wgpu 24.0.5`).

## 1. Architecture (`crates/aether_render/src/gpu/sparse_vdb.rs`, `#![forbid(unsafe_code)]`)

- **Zéro expansion `side³`** : les tuiles `8` / `128` / `4096` restent chacune un enregistrement unique (`32 o`).
- **Zéro cast de struct Rust vers WGSL** : encodage little-endian explicite (`push_i32`, `push_u32`, `push_f32`).
- **Table de hachage 3D ouverte** (`vec4u`, facteur de charge ≤ `0,5`, recherche bornée) indexant feuilles `8×8×8` (masque `64 o` LSB-first, ordre OpenVDB `x*64 + y*8 + z`, valeurs inactives hors fond conservées) et tuiles `8`/`128`/`4096`, avec division euclidienne `floor_div_i32` signée.
- **Budget VRAM GPU séparé** : `GpuSparseBudget::max_gpu_bytes` vérifié avant toute allocation (distinct de `source_bytes` CPU d'A4).
- **Entrées V1** : grilles affines `f32` `N=1` (scalaire) et `N=3` (vecteur) ; frustum non affine refusé explicitement via `affine_stream_view`.
- **Fonctions GPU livrées** : `GpuSparseVdb::from_stream`, `sample_sparse_vdb_index_gpu`, `sample_sparse_vdb_world_gpu`, `render_sparse_vdb_volume_gpu`.

## 2. Empreinte mémoire mesurée (grille réelle Blender `68 719 477 253` voxels actifs)

- Tuiles : `3` · Feuilles : `2` (`1 024` valeurs stockées) · Bornes : `[-1 000 000, 0, -32]` → `[8191, 8191, 8191]`
- `scalar_source_bytes` (A4 CPU) : **`4 571 o`** → `scalar_gpu_bytes` (packed WGSL + table hachage) : **`4 768 o`** (`4,66 Kio`)
- `vector_gpu_bytes` : **`12 960 o`** (`12,66 Kio`)

## 3. Résultats différentiels (`mapping/wave199_parity_report.json` — `8/8 PASS`)

| Test | Résultat | Err. max | Tolérance | Statut |
| --- | --- | ---: | ---: | --- |
| `sparse_active_count_68b` | `68 719 477 253` actifs, `3` tuiles, `2` leaves, `4 768 o` GPU | `0.0` | `0.0` | PASS |
| `sparse_scalar_idx_gpu_vs_blender` | Valeurs + flags `active` exacts (dont `x=-1 000 000` et inactifs hors fond) | **`2.14e-7`** | `1e-5` | PASS |
| `sparse_vector_idx_gpu_vs_blender` | `Vec3S` cisaillé + flags `active` exacts | **`2.14e-7`** | `1e-5` | PASS |
| `sparse_scalar_world_affine_gpu` | Transformation affine `row-vector` cisaillée | **`2.14e-7`** | `1e-5` | PASS |
| `sparse_cpu_gpu_exact_parity` | Bit-à-bit vs oracle CPU A4 `SparseAffineStream::sample` | **`0.0`** | `0.0` | PASS |
| `sparse_budgets_and_frustum_rejected` | `gpu_bytes`, `tiles`, `leaves`, `frustum` tous refusés | `0.0` | `0.0` | PASS |
| `sparse_raymarch_active_tile_beer_lambert` | `[0.6555, 0.4916, 0.3277, 0.1806416]` vs `exp = 0.1806421` | **`5.13e-7`** | `0.03` | PASS |
| `sparse_raymarch_inactive_tile_transparent` | Tuile inactive `density=5.0` → `[0, 0, 0, 1]` | **`0.0`** | `1e-6` | PASS |

## 4. Limites V1 connues

- Pas encore de streaming partiel par fenêtres disque (au-delà du budget CPU `SparseGrid`) ni de transformée frustum non linéaire sur GPU (V2 à coordonner avec A4).
- Pas encore de filtrage trilinéaire ni de branchement direct de `GpuSparseVdb` dans l'intégrateur `pathtrace.rs` (les grilles denses `GpuVolume` restent utilisées pour le path tracing multi-rebonds existant).

## 5. Artefacts

- [sparse_vdb.rs](../crates/aether_render/src/gpu/sparse_vdb.rs)
- [wave199_gpu_sparse_vdb.rs](../crates/aether_render/examples/wave199_gpu_sparse_vdb.rs)
- [verify_wave199.py](../tests/differential/verify_wave199.py)
- [wave199_parity_report.json](../mapping/wave199_parity_report.json)
