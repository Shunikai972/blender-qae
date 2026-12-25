# Validation — Vague 189 (AOV géométriques BVH sur Vulkan GPU + `denoise_atrous_gpu`)

## Implémentation (`crates/aether_render/` uniquement)

- [pathtrace.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/pathtrace.rs) :
  - Ajout de `GpuPathTraceAovOutput` (`depth`, `world_pos`, `normal`, `object_id`, `tri_id`) avec `pick(px, py) -> Option<(usize, usize, f32, [f32; 3], [f32; 3])>` pour le couplage direct pixel → surface / géométrie destiné à la perception IA.
  - Ajout de `render_gpu_pathtrace_aovs(objects, cfg)` exécutant un shader compute dédié `AOV_WGSL` (`OnceLock`, 4 storage buffers) sur exactement le même BVH et la même projection caméra que `render_gpu_pathtrace` (`object_id` et `tri_id` pré-BVH compactés sur 16 bits chacun dans `Tri.e2.w`).
  - Ajout de `GpuPathTraceHdrOutput::denoise_atrous_gpu(&self, cfg: &AtrousConfig)` déléguant directement à `denoise::denoise_hdr_atrous_gpu` (débruitage HDR multi-échelles 100 % GPU sans exécutable externe).
  - Test unitaire `gpu_pathtrace_aovs_and_atrous_gpu_denoise` vérifiant l'identification exacte des boîtes gauche (`0`, `px = 10`) et droite (`1`, `px = 21`), le vide central (`px = 16`), la position monde `y = -0.5` (`< 1e-3`), la normale `y < -0.99`, la profondeur et le débruitage HDR GPU.

## Résultats

- `cargo test -p aether_render --all-features --lib --quiet` : **25/25 PASS** (`4.10 s`, 0 erreur, 0 avertissement).
