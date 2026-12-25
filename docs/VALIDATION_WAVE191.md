# Validation — Vague 191 (Matériaux PBR par objet dans le G-buffer MRT EEVEE Next + cache `mrt_bind`)

## Implémentation (`crates/aether_render/` uniquement)

- [viewport.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/viewport.rs) :
  - Ajout de `ObjectMaterial { base_color, roughness, metallic, emission }` et `VulkanViewport::upload_object_materials(&mut self, mats: &[ObjectMaterial])` stockés dans `@binding(6) mat_tex` (`2 × 256 Rgba32Float`, `textureLoad`, 0 SSBO supplémentaire, jusqu'à 256 matériaux par objet).
  - Mise à jour de `fragment` et `fragment_mrt` avec `fetch_obj_mat(in.obj_id)` et ajout du terme émissif `+ base * om.em` avant ACES (permettant à `SSGI` de rebondir la vraie couleur/émission de chaque objet).
  - Mise en cache de `mrt_bind` directement dans `VulkanViewport` (supprimant la recréation du bind group MRT à chaque frame).
  - Test unitaire vérifiant qu'une boîte gauche émissive rouge (`[1, 0.1, 0.1]`, `em=2.0`) et une boîte droite métallique bleue (`[0.1, 0.25, 1]`, `metal=1.0`, `rough=0.15`) sont rendues simultanément dans une seule passe MRT EEVEE Next.

## Résultats

- `cargo test -p aether_render --all-features --lib --quiet` : **25/25 PASS** (`4.42 s`, 0 erreur, 0 avertissement).
- Benchmark RX 6600 (`wave177_eevee_perf`, `768×432`) :
  - `cold_eevee_ms = 259,52 ms`, `warm_eevee_ms = 357,32 ms`
  - `live_eevee_ms = 3,70 ms` (**~270 FPS**)
  - `live_eevee_cs_godrays_ms = 6,88 ms` (**~145 FPS**)
