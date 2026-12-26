# Validation — Vague 242 : `GpuLight::Sun` (dur/doux/volumique) et guidage solaire Nishita basse variance

- **Référence Blender** : Blender 5.2.2 LTS (`commit d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Matériel GPU** : AMD Radeon RX 6600 (`Vulkan`, `wgpu 24.0.5`)
- **Rapport JSON** : [`mapping/wave242_parity_report.json`](../mapping/wave242_parity_report.json)
- **Harnais** : [`crates/aether_render/examples/wave242_sun_guided.rs`](../crates/aether_render/examples/wave242_sun_guided.rs), [`tests/differential/verify_wave242.py`](../tests/differential/verify_wave242.py)

## Implémentations vérifiées

1. **`GpuLight::Sun { dir, color, irradiance, angle_rad }`** (`crates/aether_render/src/gpu/pathtrace.rs`, `kind == 3u`) :
   - Éclairement directionnel RGB sans atténuation `1/d²` (`dir` pointe vers le soleil, aligné sur `cfg.sun_dir` et `NishitaSkyState::sun_direction()`).
   - Échantillonnage uniforme de calotte sphérique (`cos_max = cos(0.5 * angle_rad)`) pour pénombres solaires douces exactes.
   - Intégré aussi dans `vol_eval_analytic_lights` pour faisceaux volumiques colorés à diffusion simple (`VolumeScatter`).
2. **Guidage solaire Nishita** ([`sky_nishita.rs`](../crates/aether_render/src/sky_nishita.rs), `bake_nishita_sun_light`) :
   - `sun_direction()`, `eval_rgb_no_disc()`, `bake_equirect_no_disc()`, `sun_disc_irradiance_rgb()` (quadrature `16×16` avec masquage exact d'horizon et assombrissement centre-bord `0.6`).
   - Séparation sans double comptage : dôme lisse `128×64` dans `GpuEnvMap` + disque solaire analytique exact dans `GpuLight::Sun` — **16× moins d'échantillons (`32 SPP` vs `512 SPP` W239)** avec erreur relative **divisée par 3,3×** (`0.689%` vs `2.315%` sur sol éclairé).

## Résultats (`5/5 PASS`)

| Cas | AETHER | Blender 5.2.2 LTS | `max_rel` | Tolérance | Statut |
|---|---|---|---:|---:|---|
| `sun_hard_diffuse` | `[0.63662, 0.47746, 0.31831]` | `[0.63662, 0.47746, 0.31831]` | `0.000%` | `1.0%` | PASS |
| `sun_soft_penumbra` (`20°`) | `[0.28339, 0.28339, 0.28339]` | `[0.28769, 0.28769, 0.28769]` | `1.494%` | `4.0%` | PASS |
| `nishita_guided_lit_32spp` | `[11.28667, 10.66833, 10.39798]` | `[11.32513, 10.72012, 10.47012]` | `0.689%` | `5.0%` | PASS |
| `nishita_guided_shadow_32spp` | `[1.25582, 2.31905, 4.26752]` | `[1.29157, 2.35343, 4.30049]` | `2.768%` | `5.0%` | PASS |
| `sun_volume_scatter` | `[0.24094, 0.14571, 0.07324]` | `[0.24098, 0.14573, 0.07325]` | `0.019%` | `5.0%` | PASS |

- Tests unitaires `cargo test --offline -p aether_render --all-features --lib --quiet` : **`35/35 PASS`**, `0` avertissement (`25.23s`).
