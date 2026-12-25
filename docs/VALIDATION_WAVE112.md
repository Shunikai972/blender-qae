# VALIDATION_WAVE112 — Shadow map GPU Vulkan `1024×1024` (PCF 3×3), IBL procédural et `upload_meshes` live

- **Date** : 2026-12-24
- **GPU vérifié** : AMD Radeon RX 6600 (`wgpu 24.0.5`, Vulkan, `#![forbid(unsafe_code)]`)
- **Implémentation Rust** : `crates/aether_render/src/gpu/viewport.rs`
  - **Passe 1 (`shadow_pipeline`)** : carte d'ombres directionnelle `1024×1024` `Depth32Float` (`SHADOW_RES = 1024`, bias `constant = 2, slope_scale = 1.5`), projection orthographique `light_clip`.
  - **Passe 2 (`pipeline`)** : échantillonnage **PCF 3×3** (`textureSampleCompare` + `sampler_comparison` `LessEqual`), réflexion **IBL ciel/sol procédurale** modulée par rugosité/`f0`, tone-mapping rationnel ACES.
  - **`VulkanViewport::upload_meshes(&mut self, meshes)`** : remplacement live du buffer de sommets GPU sans recréer le `Device`/pipelines.
- **Validation** :
  - `cargo test -p aether_render --features vulkan --quiet` → **`4 / 4 PASS`** (`0.19s`, `0` erreur, `0` avertissement).
  - `cargo build --quiet -p aether_cli --features vulkan --bin aether` + `python tests/verify_viewport.py` → **EXIT 0** (`Vulkan OK, FaceId/WorldPos/pick_face OK, deterministic reset, three rejected requests`).
