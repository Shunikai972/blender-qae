# Validation Wave 197 — Scène complexe 6 panneaux Cycles GPU + rebond métallique GGX VNDF Thin-Film + réflexion directe verre dépoli

> Date : **2026-12-25** · Référence : Blender 5.2.2 LTS (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, Cycles CPU non adaptatif `BOX 1.0`, `Raw`, `512 SPP`, `max_bounces = 8`) · GPU : **AMD Radeon RX 6600** (Vulkan, `wgpu 24.0.5`).

## 1. Changements dans `crates/aether_render/src/gpu/pathtrace.rs`

1. **`fresnel_f82_fss(f0, tint)`** (exact Cycles `intern/cycles/kernel/closure/bsdf_util.h:140-158`, `bsdf_microfacet.h:1021`) : `mix(F0, 1, 1/21) - B * (1/126)` branché dans `eval_analytic_lights` et la NEE Soleil pour remplacer l'approximation `f_met` dans `ggx_multiscatter_boost`.
2. **`fresnel_conductor_iridescence(...)`** : factorisation du calcul polarisé Belcour-Barla conducteur + ajout du **rebond indirect GGX VNDF métallique** (`principled_cycles && metal > 0.0`) avec `F82 Tint`, `Thin Film`, `G2/G1` et `fresnel_f82_fss` (auparavant, le rebond indirect sautait `F82` et `Thin Film` et utilisait `mix(refl_dir, diff_dir, rough*rough) * base_col`). Correction du sélecteur diélectrique `f0 = select(mix(f0_diel, 1.0, metal), f0_diel, principled_cycles)` dans la branche `(1 - metal)`.
3. **Réflexion directe analytique/Soleil GGX sur verre `PrincipledBsdf` rugueux** (`trans_w > 0.0`, `rough > 0.01`) dans `eval_analytic_lights` et NEE Soleil avec `ggx_glass_energy_comp` (`trans_col = sqrt(base_color)`). Une sonde Blender a confirmé que sans lumières directes le panneau verre dépoli valait `1.1529` à `b=8` comme à `b=24`, contre `1.3483` avec `Sun + AreaRect`.

## 2. Résultats différentiels (`mapping/wave197_parity_report.json` — `6/6 PASS`)

Un unique dispatch GPU pour les 6 panneaux simultanés (`192×96`, `512 SPP`, `max_bounces = 8`, `Sun + Point + Spot + AreaRect + HDRI`) :

| Test | Blender 5.2.2 LTS | AETHER Vulkan RX 6600 | Err. max | Tolérance | Statut |
| --- | --- | --- | ---: | ---: | --- |
| `scene_oren_nayar_multi_light` | `[0.59148, 0.58879, 0.60838]` | `[0.59173, 0.58922, 0.60876]` | **`0.000439`** | `0.03` | PASS |
| `scene_transparent_colored_shadow` | `[0.16721, 0.73741, 0.48031]` | `[0.16660, 0.73489, 0.47816]` | **`0.002521`** | `0.025` | PASS |
| `scene_alpha_over_emitter` | `[1.00076, 0.81762, 0.81101]` | `[1.01218, 0.83472, 0.82827]` | **`0.017264`** | `0.04` | PASS |
| `scene_metal_thin_film_hdri` | `[0.34023, 0.34053, 0.16295]` | `[0.34038, 0.34072, 0.16293]` | **`0.000189`** | `0.04` | PASS |
| `scene_frosted_glass_over_emitter` | `[1.23315, 1.47529, 1.60573]` | `[1.23596, 1.48159, 1.61574]` | **`0.010008`** | `0.06` | PASS |
| `scene_thin_wall_sss_spot` | `[0.63962, 0.39958, 0.28024]` | `[0.63015, 0.39206, 0.27494]` | **`0.009468`** | `0.025` | PASS |

Gains vs passe 1 pré-correctif :
- `scene_metal_thin_film_hdri` : **`0.104155 → 0.000189`** (`552×` plus précis).
- `scene_frosted_glass_over_emitter` : **`0.057884 → 0.010008`** (`5,8×` plus précis, `0,62 %` rel.).

## 3. Débit RX 6600 mesuré

- `render_192x96_512spp_ms` : **`17 797,09 ms`** (inclut compilation WGSL + 9 objets + 3 lumières analytiques + HDRI CDF MIS).
- `bench_768x432_16spp_ms` : **`810,85 ms`** (**`6,55 M path samples/s`**, contre `5,19 M/s` avant refactor).

## 4. Artefacts

- [wave197_cycles_complex_scene.rs](../crates/aether_render/examples/wave197_cycles_complex_scene.rs)
- [verify_wave197.py](../tests/differential/verify_wave197.py)
- [wave197_parity_report.json](../mapping/wave197_parity_report.json)
