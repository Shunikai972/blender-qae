# Validation Vague 253 — MIS GGX Métal/Diélectrique & Correctif `fresnel_f82_Fss` `Thin Film`

- **Référence Blender** : `5.2.2 LTS` (commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, `use_adaptive_sampling = False`, EXR `OPEN_EXR` 32 bits `Raw`).
- **Crate** : `aether_render` (`#![forbid(unsafe_code)]`, Vulkan / `wgpu 24.0.5`, AMD Radeon RX 6600).
- **Rapport JSON** : [wave253_parity_report.json](../mapping/wave253_parity_report.json)
- **Harness** : [wave253_spec_mis_thinfilm.rs](../crates/aether_render/examples/wave253_spec_mis_thinfilm.rs), [verify_wave253.py](../tests/differential/verify_wave253.py)

## Implémentations et correctifs réels (`pathtrace.rs`)

1. **Helper `intersect_finite_light` + MIS exact 2 stratégies GGX pour `Principled BSDF` (`m_spec` & `d_spec`)** :
   - Refactoring partagé de l'intersection sphère/rectangle/ellipse entre `Coat` MIS (W250) et les lobes de base isotropes `Metallic` / `Dielectric` (`aniso <= 1e-5`) sur `PointSphere` (`4u`), `SpotSphere` (`6u`), `AreaRect` (`2u`), `AreaRectSpread` (`7u`), `AreaDisk`/`AreaEllipse` (`5u`), `AreaDiskSpread`/`AreaEllipseSpread` (`8u`).
   - Pondération Veach balance-heuristic sur le terme spéculaire de base uniquement, avec préservation exacte de l'atténuation `Sheen` et `Coat` (`w_pre`) et du boost multi-scatter GGX (`ggx_multiscatter_boost`).
2. **Correctif exact Cycles `fresnel_f82_Fss` sur `Thin Film` conducteur (`bsdf_microfacet.h:1021`)** :
   - Suppression du remplacement erroné `f_fss = f_met;` sur les 3 sites (`eval_analytic_lights`, soleil direct, rebond indirect GGX VNDF) : Cycles conserve toujours `fresnel_f82_Fss(f0, b)` dans `microfacet_ggx_preserve_energy`, même lorsque `Thin Film Thickness > 0.1`.
   - Incidence normale centrée (`W253`, `fov=0.5°`) : **`0.005%`** (`4.50445` vs `4.50424`). Note honnête : sur `W193` (`16×16`, `fov=39.6°`, pixel `idx = (7*16+8)` décalé de l'axe), l'écart géométrique de cadrage/pixel reste à `0.05202` (`1.78%`, `area_toon_bsdf` amélioré `0.00652 → 0.000765`).

## Résultats (`6/6 PASS`, tolérance `2.5%`, `256 SPP` sauf `Thin Film` `512 SPP`)

| Cas | Aether | Blender 5.2.2 LTS | `max_rel` | Statut |
|---|---:|---:|---:|---|
| `metal_r003_point_sphere` | `[13.91458, 10.59279, 6.30351]` | `[13.93662, 10.60957, 6.31349]` | `0.158%` | PASS |
| `metal_r005_area_rect` | `[10.13596, 10.13596, 10.96477]` | `[10.15192, 10.15192, 10.98204]` | `0.157%` | PASS |
| `diel_r003_point_sphere` | `[0.94280, 0.95203, 0.98202]` | `[0.94147, 0.95079, 0.98089]` | `0.141%` | PASS |
| `diel_r004_area_disk` | `[1.41570, 1.55064, 1.38296]` | `[1.41709, 1.55266, 1.38447]` | `0.130%` | PASS |
| `coat_diel_r003_spot_sphere` | `[2.14383, 2.05235, 2.00388]` | `[2.14261, 2.05117, 2.00268]` | `0.060%` | PASS |
| `metal_thin_film_f82_fss_peak` | `[4.50445, 2.88877, 2.82290]` | `[4.50424, 2.88864, 2.82277]` | **`0.005%`** | PASS |
