# Validation Wave 159 — Parité numérique Cycles float32 EXR : `BsdfTransparent`, `MixShader`, et miroir métallique `PrincipledBsdf`

- **Référence Blender** : `Blender 5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Date** : 2026-12-24
- **Exécution** : [wave159_cycles_ext.rs](file:///<AETHER_ROOT>/crates/aether_render/examples/wave159_cycles_ext.rs) (`render_gpu_shader_trees_hdr_black_world` sur **AMD Radeon RX 6600 Vulkan**) vs [verify_wave159.py](file:///<AETHER_ROOT>/tests/differential/verify_wave159.py) ([wave159_parity_report.json](file:///<AETHER_ROOT>/mapping/wave159_parity_report.json)) : **`3/3 PASS`** :
  - `cycles_vulkan_transparent` : `[0.25, 0.5, 0.799999535]` vs `[0.25, 0.5, 0.79999954]`, **`max_err = 4.92e-9`**.
  - `cycles_vulkan_mix_em_trans` (`64 spp` stochastique) : `[1.0, 0.4, 0.4]` vs `[1.0, 0.359375, 0.359375]`, **`max_err = 0.0406`**.
  - `cycles_vulkan_metal_mirror` (`metallic = 1.0`, `roughness = 0.0`, 2 rebonds) : `[1.4400003, 0.56, 0.1999999]` vs `[1.4399997, 0.5600001, 0.19999994]`, **`max_err = 5.96e-7`**.
- **Cargo** : `required-features = ["vulkan"]` ajouté dans [Cargo.toml](file:///<AETHER_ROOT>/crates/aether_render/Cargo.toml).
