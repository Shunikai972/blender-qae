# Validation — Vague 239 : Path tracing monde réel avec ciels physiques purs Rust (`Hosek-Wilkie` & `Nishita MS/SS` + ombre disque solaire CDF MIS)

- **Date** : 2026-12-25
- **Moteur de référence** : Blender 5.2.2 LTS (`commit d13f752e3b9c4f8c261cda552b1021f8bcc0382c`), Cycles CPU, `max_bounces=2`, `use_adaptive_sampling=False`, `view_transform='Raw'`, `OPEN_EXR 32-bit`.
- **GPU AETHER** : **AMD Radeon RX 6600** (Vulkan, `wgpu 24.0.5`), `bake_equirect()` → `GpuEnvMap` CDF 2D sin-pondérée + MIS Veach.
- **Rapport JSON** : [wave239_parity_report.json](../mapping/wave239_parity_report.json)
- **Test différentiel** : [verify_wave239.py](../tests/differential/verify_wave239.py)
- **Exemple Rust** : [wave239_sky_world_pt.rs](../crates/aether_render/examples/wave239_sky_world_pt.rs)

## Résultats (`7/7 PASS`, `EXIT 0`, `1m08s`)

| Cas | AETHER (RGB) | Blender 5.2.2 (RGB) | `max_abs` | `max_rel` | Statut |
|---|---|---|---:|---:|:---:|
| `hosek_world_diffuse_ground` | `[0.0340, 0.0548, 0.0904]` | `[0.0340, 0.0548, 0.0907]` | `0.000275` | `0.3033%` | PASS |
| `hosek_world_sky_ray` | `[0.0504, 0.0883, 0.1457]` | `[0.0503, 0.0882, 0.1456]` | `0.000107` | `0.1778%` | PASS |
| `nishita_ms_world_diffuse_ground` | `[1.7751, 2.9997, 5.1980]` | `[1.7659, 2.9929, 5.1991]` | `0.009183` | `0.5200%` | PASS |
| `nishita_ss_world_diffuse_ground` | `[1.7250, 2.1405, 2.9632]` | `[1.7158, 2.1345, 2.9627]` | `0.009196` | `0.5359%` | PASS |
| `nishita_ms_sun_lit` | `[11.0630, 10.4838, 10.2644]` | `[11.3251, 10.7201, 10.4701]` | `0.262140` | `2.3147%` | PASS |
| `nishita_ms_sun_shadow` | `[1.2485, 2.3032, 4.2356]` | `[1.2916, 2.3534, 4.3005]` | `0.064870` | `3.3343%` | PASS |
| `nishita_sun_disc_casts_shadow` | `lit=11.0630 / sh=1.2485` (`ratio=0.1129`) | `ratio=0.1140` | `Δ=0.0011` | — | PASS |

## Note
- `nishita_ms_sun_lit` et `nishita_ms_sun_shadow` sont comparés entre un rendu GPU Vulkan utilisant une texture équirectangulaire `512×256` cuite par `NishitaSkyState::bake_equirect` (CDF MIS) et l'évaluateur analytique/soleil direct de Blender 5.2.2 LTS Cycles (`use_sun_guiding`). L'écart d'environ `2,3 %` au soleil provient de la discrétisation `512×256` du disque de `2,5°`.
- Le câblage d'une API de haut niveau `GpuWorldSky` (auto-cuisson `Hosek`/`Nishita` sans appel manuel à `bake_equirect`) et `use_sun_guiding` reste ouvert.
