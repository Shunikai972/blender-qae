# Validation — Vague 195 (`roughness`/`metallic` par objet en SSR GPU + `motion_vectors` AOV caméra)

## Implémentation (`crates/aether_render/` uniquement)

- [viewport.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/viewport.rs) :
  - `fragment_mrt` écrit désormais `rough` dans `direct.w` et `metal` dans `alb.w` (ciel clair : `direct.w = 1.0`, `alb.w = 0.0`).
  - `COMBINE_QUANT_WGSL` (`eevee_combine_rm`) alimente directement `sc.rm_buf` (`@binding(7)`) depuis `direct_buf.w` et `alb_buf.w` sur le GPU, supprimant totalement le remplissage CPU `rm_buf` (champ mort `rm_key` supprimé).
- [pathtrace.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/pathtrace.rs) :
  - Ajout de `render_gpu_pathtrace_motion_vectors(objects, cfg) -> Result<Vec<[f32; 2]>, String>` calculant les vecteurs mouvement exacts en pixels (`p_end_px − p_start_px`) depuis le mouvement de caméra `(cam_pos, cam_target) → (cam_pos_end, cam_target_end)` sur les impacts primaires BVH GPU (`[0, 0]` sur le fond).
  - Test unitaire vérifiant `mv_static ≈ [0, 0]` et `mv_pan.x < -1.5, |mv_pan.y| < 1e-2` pour un panoramique caméra à droite.

## Résultats

- `cargo test -p aether_render --all-features --lib --quiet` : **25/25 PASS** (`4.41 s`, `rm_key` nettoyé après ce run pour `0` avertissement).
- Benchmark RX 6600 (`wave177_eevee_perf`, `768×432`) : `live_eevee_ms = 4,23 ms` (`236 FPS`), `live_eevee_cs_godrays_ms = 7,11 ms` (`141 FPS`).
