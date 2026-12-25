# AETHER · Validation de la vague 131

## Normales tangentes, bump, déplacement, volumes, BSDF et compositor GPU

- **Référence Blender** : Blender `5.2.2 LTS`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c` (hash `d13f752e3b9c`).
- **Tests Cargo** : `cargo test -p aether_render --all-features --quiet` → **`13/13 PASS`**.
- **Suite différentielle** : `python tests/differential/verify_wave131.py` → **`8/8 PASS`**.
- **Rapport JSON** : [mapping/wave131_parity_report.json](../mapping/wave131_parity_report.json).

## Corrections portées depuis `upstream/blender`

1. **`VolumeAbsorption` (`crates/aether_render/src/gpu/pathtrace.rs`)** : utilisation du coefficient d'absorption Cycles `max(0, 1 - color) * tau` au lieu de `color * tau` → écart maximal tombé à **`4.14e-5`** contre Cycles EXR 32 bits.
2. **`bump_shadowing_term` (`intern/cycles/kernel/closure/bsdf.h:94-154`)** : porté dans `PATHTRACE_WGSL` pour les normales modifiées par `NormalMap` / `Bump` → ratio `toward/flat` **`1.41404`** contre **`1.41434`** sous Cycles (écart `0.00030`).
3. **`node_composite_bright_contrast` (`gpu_shader_compositor_bright_contrast.glsl:13-31`)** : porté dans le nouveau module GPU `crates/aether_render/src/gpu/compositor.rs` → erreur `BrightContrast` tombée de `0.08662` à **`4.02e-8`**.

## Nouveaux modules

- `crates/aether_render/src/displacement.rs` : déplacement géométrique pur Rust piloté par `ShaderNodeTree` (`Displacement` scalaire le long des normales, `VectorDisplacement`, protection anti-cycle).
- `crates/aether_render/src/gpu/compositor.rs` : passes GPU Vulkan HDR RGBA (`Invert`, `RgbToBw`, `Gamma`, `BrightContrast`, `Clamp`, `ColorBalance`, `AlphaOver`, `Mix` `Mix/Add/Multiply/Screen`, flou gaussien séparable H/V).
- `crates/aether_render/src/gpu/pathtrace/tree.rs` & `procedural.wgsl` : repère tangent UV `(T, B)`, `NormalMap` en espace tangent, `Bump` procédural par différences finies sur graphes liés (`TexNoise`, `TexWave`, `TexVoronoi`, `TexImage`, `Math*`, etc.) injectés dans la normale d'ombrage et dans les guides OIDN.

## Résultats mesurés

| Contrôle | Statut | Valeurs clés |
| --- | --- | --- |
| `tangent_normal_map_ratio_vs_cycles` | PASS | ratio AETHER `[1.41404, 0.0]` vs Cycles `[1.41434, 0.0]` |
| `procedural_bump_tilts_shading_normal` | PASS | variance `bump = 0.04774` vs `flat = 0.0` |
| `geometric_displacement_exact_vs_blender` | PASS | `max_err = 1.40e-8` sur grille `5×5` |
| `volume_absorption_beer_lambert_vs_cycles` | PASS | AETHER `[0.28577, 0.73115, 1.0]` vs Cycles `[0.28573, 0.73112, 1.0]`, `err = 4.14e-5` |
| `bsdf_transparent_mix_add_vs_cycles` | PASS | `trans = 7.62e-7`, `mix = 0.00521`, `add = 0.01250` |
| `indirect_red_color_bleeding` | PASS | proche `[0.887, 0.715, 0.715]` vs loin `[0.804, 0.804, 0.804]` |
| `gpu_compositor_vs_blender_522` | PASS | `inv = 2.38e-8`, `bw = 1.52e-8`, `gam = 3.07e-8`, `bc = 4.02e-8`, `ao = 1.19e-8`, blur `0.1621 > 0.0983` |
| `multi_res_multi_seed_determinism` | PASS | répétition bit-exacte, seed différente distincte, `128×96 = 12 288` px |
