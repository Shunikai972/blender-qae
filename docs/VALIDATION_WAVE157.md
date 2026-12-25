# Validation Wave 157 — Réflexions espace-écran (SSR) Vulkan & verre diélectrique exact en monde noir

- **Référence Blender** : `Blender 5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Date** : 2026-12-24
- **Composants livrés (pur Rust, `#![forbid(unsafe_code)]`)** :
  1. **Screen-Space Reflections (SSR) en WGSL compute sur Vulkan GPU** ([ssr.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/ssr.rs), [gpu.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu.rs)) :
     - Ray-marching contre le buffer de profondeur (seuil strict `diff > 0.02` évitant l'auto-intersection sur surfaces planes), pondération Fresnel (Schlick) × rugosité, repli lisse vers la sonde L1 SH.
     - Testé en direct sur **AMD Radeon RX 6600 Vulkan** (`gpu_ssr_reflects_bright_red_pillar_on_glossy_metal_vulkan`) : `aether_render --all-features` **`19/19 PASS`** (`0` avertissement).
  2. **Mode monde noir (`render_gpu_shader_trees_hdr_black_world`)** ([pathtrace.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/pathtrace.rs), [tree.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/pathtrace/tree.rs)) :
     - Exploite le canal inutilisé `fog_col.w` (`0.0` par défaut, zéro changement de signature existante ni de comportement ciel par défaut) pour désactiver le ciel procédural quand le monde Blender vaut `Strength = 0.0`.
     - **Parité `BsdfGlass` (`IOR = 1.5`, `64 spp`)** ([verify_wave156.py](file:///<AETHER_ROOT>/tests/differential/verify_wave156.py), [wave156_parity_report.json](file:///<AETHER_ROOT>/mapping/wave156_parity_report.json)) : **`[0.921875, 0.921875, 0.921875]`** (`59/64` Cycles) vs **`[0.90625, 0.90625, 0.90625]`** (`58/64` AETHER Vulkan), **`max_err = 0.015625`** (1 échantillon Monte-Carlo, zéro teinte bleue résiduelle).
- **Non-régression complète** : `verify_wave117.py` **`4/4 PASS`**, `verify_wave155.py` **`3/3 PASS`**, `verify_wave156.py` **`4/4 PASS`**, `aether_render --all-features` **`19/19 PASS`**.
