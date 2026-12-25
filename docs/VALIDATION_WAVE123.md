# VALIDATION_WAVE123

## Objectif
Ajouter l'**échantillonnage de textures UV RGBA8** (`GpuTexture`, `@binding(5) tex_rgba`, interpolation barycentrique) dans le **Path Tracer compute BVH Vulkan** (`crates/aether_render/src/gpu/pathtrace.rs`) et corriger deux défauts physiques/caméra révélés par la comparaison différentielle contre **Blender 5.2.2 LTS Cycles**.

## Défauts réels détectés & corrigés
1. **Roulis caméra zénithal `90°`** dans `PATHTRACE_WGSL` : lorsque `|fwd.z| > 0.98`, `up_hint` utilisait `(1,0,0)` au lieu de `(0,1,0)` (corrigé pour correspondre au CPU et à Blender).
2. **Fresnel diélectrique & double comptage soleil** : remplacement du réflecteur blanc fixe `0.08` par **Fresnel de Schlick (`F0 = 0.04`)**, et suppression du disque solaire sur les rebonds indirects `b > 0` (déjà échantillonné par NEE). Résultat : erreur chromatique sur `verify_wave117.py` réduite de **`0.10946` → `0.07616`**.

## Fichiers modifiés / créés
- `crates/aether_render/src/gpu/pathtrace.rs` (`Tri` 96 B avec `uv01`/`uv2_flag`, `GpuTexture`, `render_gpu_pathtrace_full`, `sample_tex_rgb`, Schlick Fresnel, `up_hint`, `with_sun`)
- `crates/aether_render/Cargo.toml` (`[[example]] wave123_uv`)
- `crates/aether_render/examples/wave123_uv.rs` (nouveau)
- `tests/differential/verify_wave123.py` (nouveau)
- `mapping/wave123_parity_report.json` (nouveau)

## Résultats (`python tests/differential/verify_wave123.py` — **4/4 PASS**, `EXIT=0`)
- `gpu_pathtrace_uv_quadrant_tl_vs_cycles` (Rouge) : err **`0.0608`** (tolérance `0.15`).
- `gpu_pathtrace_uv_quadrant_tr_vs_cycles` (Vert) : err **`0.0658`**.
- `gpu_pathtrace_uv_quadrant_bl_vs_cycles` (Bleu) : err **`0.0918`**.
- `gpu_pathtrace_uv_quadrant_br_vs_cycles` (Jaune) : err **`0.0103`**.
- Replay `verify_wave117.py` : **`4/4 PASS`** (err chromatique cube **`0.07616`**).
