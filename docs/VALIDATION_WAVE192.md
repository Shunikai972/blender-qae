# Validation — Vague 192 (AOV géométriques BVH 32 bits sans plafond 65 535 + Ambient Occlusion GPU en une passe)

## Implémentation (`crates/aether_render/` uniquement)

- [pathtrace.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/pathtrace.rs) :
  - Passage de `render_gpu_pathtrace_aovs` en **identifiants 32 bits complets** (`@binding(5) out_ids: array<vec2u>`, `obj_id + 1` dans `Tri.e2.w` et `orig_tri_idx + 1` dans `Tri.uv2_flag.w`), supprimant définitivement la limite 16 bits (`65 535` triangles) de la Vague 189.
  - Ajout de `occ_dist(orig, dir, max_t)` et de `render_gpu_pathtrace_ao(objects, cfg, distance, samples)` calculant l'**Ambient Occlusion hémisphérique cosinus-pondérée** (`64` rayons dans le test) dans la **même passe BVH** que les AOV primaires (`depth`, `world_pos`, `normal`, `object_id`, `tri_id`).
  - Extension du test unitaire `gpu_pathtrace_aovs_and_atrous_gpu_denoise` vérifiant que l'AO de la jonction sol/mur (`min_floor_ao < 0.65`) est nettement plus occluse que le sol exposé (`open_ao > min_floor_ao + 0.25`).

## Résultats

- `cargo test -p aether_render --all-features --lib --quiet` : **25/25 PASS** (`4.63 s`, 0 erreur, 0 avertissement).
