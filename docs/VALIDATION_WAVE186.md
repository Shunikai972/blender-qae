# Validation — Vague 186 (GGX VNDF Heitz 2018 pour `BsdfGlass` / `BsdfRefraction` / `Principled BSDF Transmission` sous HDRI)

## Correctifs et implémentation (`crates/aether_render/` uniquement)

- [pathtrace.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/pathtrace.rs) :
  - Ajout de `ggx_sample_vndf_world` (Heitz 2018, `upstream/blender/intern/cycles/kernel/closure/bsdf_microfacet.h:230-260`) et `ggx_lambda_iso` avec pondération exacte `(1 + λ_i) / (1 + λ_i + λ_o)` (`bsdf_microfacet.h:912-913`).
  - Mise à niveau de `BsdfGlass` (`kind == 3u`) et `BsdfRefraction` (`kind == 4u`) sur Fresnel diélectrique exact (`fresnel_dielectric_cos`), `eta_ratio = exiting ? 1/ior : ior`, et teinte identique réflexion/transmission (`svm/closure.h:760-838`).
  - Mise à niveau de `Principled BSDF` Transmission (`kind == 0u && trans_w > 0`) conformément à `svm/closure.h:395-417` : réflexion diélectrique teintée à F0 par `Specular Tint`, transmittance `sqrt(clamped_base_color)` par traversée (donnant `base_color` sur une dalle fermée), et suppression du bug critique dans `principled_cycles` (ajout de `surface.trans_w > 0.0` qui évitait une fuite diffuse héritée).
- Exemple & suite différentielle : [wave186_cycles_glass_hdr.rs](file:///<AETHER_ROOT>/crates/aether_render/examples/wave186_cycles_glass_hdr.rs), [verify_wave186.py](file:///<AETHER_ROOT>/tests/differential/verify_wave186.py), [wave186_parity_report.json](file:///<AETHER_ROOT>/mapping/wave186_parity_report.json).

## Résultats différentiels vs Blender 5.2.2 LTS (`d13f752e3b9c`, float32 EXR, BOX filter, `use_adaptive_sampling = False`)

Note méthodologique : avec l'adaptive sampling par défaut de Blender, le pixel central de `principled_rough_glass_hdri` s'était arrêté prématurément (`0.9079` vs `0.9456`). Désactiver `use_adaptive_sampling` (aucune modification de tolérance ni du code Rust) ramène Blender à `[0.5374, 0.6360, 0.9434]`, soit **`2.22e-3`** d'écart (`0.23 %` rel.) :

| Cas | Blender 5.2.2 LTS | AETHER Vulkan | `max_err` | Tolérance | Statut |
| --- | --- | --- | ---: | ---: | --- |
| `cycles_vulkan_principled_glass_slab_tinted` | `[1.1444, 1.5494, 1.0992]` | `[1.1422, 1.5466, 1.0985]` | `2.85e-3` | `0.025` | PASS |
| `cycles_vulkan_principled_rough_glass_hdri` | `[0.5374, 0.6360, 0.9434]` | `[0.5388, 0.6378, 0.9456]` | `2.22e-3` | `0.030` | PASS |
| `cycles_vulkan_bsdf_glass_smooth` | `[1.2114, 1.5520, 1.5543]` | `[1.2177, 1.5582, 1.5581]` | `6.32e-3` | `0.025` | PASS |
| `cycles_vulkan_principled_sheen_coat_hdri` | `[0.3330, 0.4922, 1.1215]` | `[0.3228, 0.4783, 1.0965]` | `2.49e-2` | `0.030` | PASS |

## Tests unitaires

- `cargo test -p aether_render --all-features --lib --quiet` : **24/24 PASS** (`13.86 s`, 0 erreur, 0 avertissement).
