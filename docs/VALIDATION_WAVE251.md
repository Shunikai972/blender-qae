# Validation Vague 251 — Audit `Principled BSDF` sous lumières analytiques rasantes

- **Référence Blender** : `5.2.2 LTS` (commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, `use_adaptive_sampling = False`, EXR `OPEN_EXR` 32 bits `Raw`).
- **Crate** : `aether_render` (`#![forbid(unsafe_code)]`, Vulkan / `wgpu 24.0.5`, AMD Radeon RX 6600).
- **Rapport JSON** : [wave251_parity_report.json](../mapping/wave251_parity_report.json)
- **Harness** : [wave251_principled_analytic_audit.rs](../crates/aether_render/examples/wave251_principled_analytic_audit.rs), [verify_wave251.py](../tests/differential/verify_wave251.py)

## Correctif réel (`Surface.is_pbr`)

- Ajout du champ local WGSL `is_pbr: f32` à `Surface` dans [pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs#L136-L140) (`0.0` dans `surf(...)` et les nœuds Hair Chiang/Huang, `1.0` uniquement pour `K::PrincipledBsdf` dans [tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs#L3446)).
- Active désormais le chemin Cycles `principled_cycles` même lorsque tous les sockets d'un `Principled BSDF` diélectrique sont aux valeurs par défaut (`Specular IOR Level = 0.5`, `IOR = 1.5`, `Metallic = 0.0`), rétablissant le lobe spéculaire diélectrique GGX 4% (auparavant omis : `[0.0631, 0.1199, 0.1988]` vs Blender `[0.2276, 0.2728, 0.3389]`).
- Compatibilité conservée avec `separate_uv_atlases_on_gpu` (`36/36` tests unitaires verts) via la garde `!(surface.emission > 0.0 && surface.em_col.x < 0.0)` lorsqu'un `PrincipledBsdf` legacy émet via `Base Color` sans socket `Emission Color` relié.

## Résultats (`7/7 PASS`, tolérance `3.0%`)

| Cas | Aether | Blender 5.2.2 LTS | `max_rel` | Statut |
|---|---:|---:|---:|---|
| `default_principled_dielectric_point_sphere` | `[0.22728, 0.27261, 0.33884]` | `[0.22756, 0.27278, 0.33886]` | `0.124%` | PASS |
| `principled_sheen_coat_area_disk` | `[1.00797, 1.05682, 1.12974]` | `[1.01063, 1.05926, 1.13182]` | `0.264%` | PASS |
| `principled_coat_tint_normal_spot_sphere` | `[0.24866, 0.14598, 0.11093]` | `[0.24928, 0.14658, 0.11151]` | `0.520%` | PASS |
| `principled_aniso_metal_urena_area` | `[4.78624, 3.90162, 2.59151]` | `[4.80189, 3.91437, 2.59996]` | `0.326%` | PASS |
| `principled_thin_film_diel_point_sphere` | `[0.34067, 0.41624, 0.47913]` | `[0.34075, 0.41614, 0.47884]` | `0.061%` | PASS |
| `principled_oren_nayar_area_spread` | `[0.66712, 0.37295, 0.18065]` | `[0.66332, 0.37082, 0.17961]` | `0.576%` | PASS |
| `principled_rough_glass_point_sphere` | `[0.43572, 0.41411, 0.39239]` | `[0.43527, 0.41368, 0.39199]` | `0.104%` | PASS |
