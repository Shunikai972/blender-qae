# Validation Vague 250 — `AreaDiskSpread`, `Principled BSDF` & Correctifs `Coat` / MIS / Double Atténuation

- **Référence Blender** : `5.2.2 LTS` (commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, `use_adaptive_sampling = False`, EXR `OPEN_EXR` 32 bits `Raw`).
- **Crate** : `aether_render` (`#![forbid(unsafe_code)]`, Vulkan / `wgpu 24.0.5`, AMD Radeon RX 6600).
- **Rapport JSON** : [wave250_parity_report.json](../mapping/wave250_parity_report.json)
- **Harness** : [wave250_disk_spread_pbr.rs](../crates/aether_render/examples/wave250_disk_spread_pbr.rs), [verify_wave250.py](../tests/differential/verify_wave250.py)

## Implémentations et correctifs réels (`pathtrace.rs`)

1. **`GpuLight::AreaDiskSpread` (`kind == 8u`)** :
   - Émetteurs `DISK` et `ELLIPSE` avec `spread` (`scene/light.cpp:258-268`), encodage zéro octet supplémentaire dans `EmTri` (`axis_u * size_x`, `axis_v * size_y`, `e1_cdf.w = tan_half_spread`, `rad_pdf.w = normalize_spread`), support surface et volume.
2. **Correctif Fresnel `Coat` au demi-vecteur (`bsdf_microfacet.h:730-733`)** :
   - Le lobe spéculaire `Coat` évalue désormais `fresnel_dielectric_cos(dot(wi_l, hv_c), coat_ior)` (au lieu de `cos_tc` au seul angle de vue) dans `eval_analytic_lights` et pour le soleil direct.
3. **MIS exact 2 stratégies GGX pour `Coat` sur lumières analytiques finies** :
   - Nouveaux helpers `ggx_iso_ndf_pdf` et `ggx_iso_sample_h` + intersection analytique sphère/rectangle/ellipse avec `shadow_visibility`.
   - Pondération Veach balance-heuristic sur `PointSphere` (`4u`), `SpotSphere` (`6u`), `AreaRect` (`2u`), `AreaRectSpread` (`7u`), `AreaDisk`/`AreaEllipse` (`5u`), `AreaDiskSpread`/`AreaEllipseSpread` (`8u`), éliminant le bruit Poisson extrême à `Coat Roughness = 0.03` (`alpha = 0.0009`).
4. **Correctif critique de double atténuation `Sheen`/`Coat` devant `eval_analytic_lights`** :
   - Sauvegarde de `orig_thru_l = throughput` avant l'évaluation `Sheen`/`Coat` du soleil direct : `eval_analytic_lights` applique sa propre hiérarchie `Sheen -> Coat -> Base` depuis `w_l = 1.0`. Sans ce correctif, `Coat` subissait `(1 - cw * f_coat) * coat_att` une fois de trop et la base subissait `(1 - cw * f_coat)^2 * coat_att^2`.
   - Diagnostic isolé supplémentaire reporté en Vague 251 : `principled_cycles` (`pathtrace.rs:2538`) vaut `false` lorsque tous les sockets d'un `Principled BSDF` diélectrique sont aux valeurs par défaut (`Specular IOR Level = 0.5`, `IOR = 1.5`), omettant le lobe spéculaire diélectrique à 4% (`coat0_spec05` : `[0.0631, 0.1199, 0.1988]` vs Blender `[0.2276, 0.2728, 0.3389]`).

## Résultats (`5/5 PASS`, tolérance `3.0%`)

| Cas | Aether | Blender 5.2.2 LTS | `max_rel` | Statut |
|---|---:|---:|---:|---|
| `area_disk_spread45` | `[11.54027, 10.38624, 9.23221]` | `[11.58553, 10.42698, 9.26843]` | `0.391%` | PASS |
| `area_ellipse_spread55_offaxis` | `[6.70211, 7.49059, 7.88483]` | `[6.69114, 7.47833, 7.87193]` | `0.164%` | PASS |
| `area_disk_spread45_volume` | `[1.41132, 1.99938, 2.35221]` | `[1.40808, 1.99479, 2.34681]` | `0.230%` | PASS |
| `pbr_metal_urena_area` | `[7.08647, 5.66137, 3.53976]` | `[7.08135, 5.65727, 3.53718]` | `0.073%` | PASS |
| `pbr_coat_point_sphere` | `[1.11191, 1.10975, 1.12728]` | `[1.11273, 1.11039, 1.12769]` | **`0.074%`** | PASS |

Progression sur `pbr_coat_point_sphere` : `5.936%` (avant correctif) → `5.905%` (Fresnel demi-vecteur seul) → `5.873%` (MIS `Coat` seul, exposant `-7.2%` dû à la double atténuation) → **`0.074%`** (après `orig_thru_l`).
