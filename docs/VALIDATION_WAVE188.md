# Validation — Vague 188 (Verre `Principled BSDF Thin Wall` + éclairage `Spot` et `AreaRect` en volume 3D)

## Implémentation (`crates/aether_render/` uniquement)

- [pathtrace.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/pathtrace.rs) :
  - Port exact de `bsdf_thin_glass_fresnel` et `bsdf_thin_glass_transmission_roughness` (`upstream/blender/intern/cycles/kernel/closure/bsdf_microfacet.h:1240-1360`) pour `Principled BSDF` avec `Thin Wall = 1.0` et `Transmission Weight > 0.0` :
    - Série géométrique incohérente de réflexions internes `t' = c·t₁·t₂ / (1 − (r₂·c)²)`, `r' = r₁ + t'·r₂·c` avec Beer-Lambert oblique `c = base_color^(1 / cos_t)`.
    - Élargissement de rugosité Kulla-Conty `α_tr = α · √(3.4 · (η − 1) · (η − 0.5)² / η³)`.
    - GGX VNDF Heitz 2018 pour la réflexion et la transmission rugueuse ; rayon non dévié pour le verre mince lisse.
- Exemple & suite différentielle : [wave188_cycles_thin_glass_vol_lights.rs](file:///<AETHER_ROOT>/crates/aether_render/examples/wave188_cycles_thin_glass_vol_lights.rs), [verify_wave188.py](file:///<AETHER_ROOT>/tests/differential/verify_wave188.py), [wave188_parity_report.json](file:///<AETHER_ROOT>/mapping/wave188_parity_report.json).

## Résultats différentiels vs Blender 5.2.2 LTS (`d13f752e3b9c`, float32 EXR, BOX filter, `use_adaptive_sampling = False`, 2048 SPP)

| Cas | Blender 5.2.2 LTS | AETHER Vulkan | `max_err` | Tolérance | Statut |
| --- | --- | --- | ---: | ---: | --- |
| `cycles_vulkan_thin_glass_smooth` | `[1.1383, 1.5473, 1.0910]` | `[1.1367, 1.5453, 1.0901]` | `1.93e-3` | `0.020` | PASS |
| `cycles_vulkan_thin_glass_rough` (`r = 0.3`) | `[0.5106, 0.6754, 0.9502]` | `[0.5087, 0.6729, 0.9467]` | `3.46e-3` | `0.020` | PASS |
| `cycles_vulkan_vol_spot_light` (`400 W`, `g = +0.25`) | `[0.0387, 0.0370, 0.0301]` | `[0.0383, 0.0366, 0.0299]` | `4.25e-4` | `0.020` | PASS |
| `cycles_vulkan_vol_area_light` (`400 W`, `2×2` norm.) | `[0.1196, 0.1443, 0.1698]` | `[0.1195, 0.1442, 0.1696]` | `1.83e-4` | `0.020` | PASS |

## Tests unitaires et régressions

- `cargo test -p aether_render --all-features --lib --quiet` : **24/24 PASS** (`13.50 s`, 0 erreur, 0 avertissement).
- Régression `verify_wave186.py` : **4/4 PASS**.
