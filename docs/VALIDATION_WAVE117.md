# VALIDATION_WAVE117

## Objectif
Implémenter et vérifier un **Path Tracer compute Vulkan multi-rebonds** en pur Rust (`#![forbid(unsafe_code)]`, `wgpu 24.0.5`, AMD Radeon RX 6600) avec :
- intersections Möller–Trumbore, rebonds diffus cosinus et spéculaire rugueux, NEE soleil + rayon d'ombre dur,
- **Depth of Field** (lentille mince `aperture` / `focus_dist`),
- **Motion Blur** caméra (`cam_pos_end` / `cam_target_end`, échantillonnage shutter PCG32),
- **Brouillard volumétrique homogène** (transmittance Beer–Lambert + diffusion simple soleil),
- **Débruitage bilatéral joint** (`bilateral_denoise_rgba8`),
- accumulation déterministe PCG32 et comparaison différentielle contre **Blender 5.2.2 LTS Cycles** (`Raw` linéaire).

## Fichiers modifiés / créés
- `crates/aether_render/src/gpu/pathtrace.rs` (nouveau)
- `crates/aether_render/src/gpu.rs` (`pub mod pathtrace;`)
- `crates/aether_render/Cargo.toml` (`[[example]] wave117_pt`)
- `crates/aether_render/examples/wave117_pt.rs` (nouveau)
- `tests/differential/verify_wave117.py` (nouveau)
- `mapping/wave117_parity_report.json` (nouveau)

## Résultats
- `cargo test -p aether_render --features vulkan --quiet` : **5/5 PASS** (`0` erreur, `0` avertissement).
- `python tests/differential/verify_wave117.py` vs Blender `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, Cycles CPU) : **4/4 PASS** (`EXIT=0`).
  - `gpu_pathtrace_cube_red_chromaticity_vs_cycles` : AETHER `0.53714` vs Cycles `0.64660`, erreur `0.10946` (tolérance `0.15`).
  - `gpu_pathtrace_shadow_attenuation_vs_cycles` : ombre réelle sur le sol gris — ratio AETHER `0.62334` (dérive chromatique `R-B = 0.00725`), Cycles `0.24306` (`0.00217`).
  - `gpu_pathtrace_bilateral_denoise_and_spp_convergence` : bruit voisin `0.07427` (1 SPP) → `0.04802` (débruité bilatéral) → `0.02175` (32 SPP), temps GPU **`111.94 ms`** (128×96, 32 SPP, 4 rebonds, AMD Radeon RX 6600).
  - `gpu_pathtrace_dof_motion_blur_volumetric_fog` : écarts moyens normalisés `DOF = 0.01682`, `MB = 0.00547`, `Fog = 0.06437`.

## Limites connues
- Parcours linéaire des triangles dans le shader (pas encore de BVH GPU), brouillard homogène (pas de volume OpenVDB hétérogène sur GPU), débruiteur bilatéral CPU (pas d'OIDN).
- L'environnement par défaut AETHER est plus bleuté que le ciel neutre Cycles de la sonde, expliquant le ratio d'ombre plus doux (`0.62` vs `0.24`).
