# Validation — Vague 161

- **Référence Blender** : Blender 5.2.2 LTS (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`), Cycles CPU `float32` OpenEXR (`Raw`, monde noir, soleil directionnel `energy = π`).
- **Tables Cycles exactes** : [`crates/aether_render/src/gpu/pathtrace/cycles_tables.rs`](../crates/aether_render/src/gpu/pathtrace/cycles_tables.rs) (Apache-2.0, extraites de `upstream/blender/intern/cycles/scene/shader.tables` : `table_sheen_ltc[3072]`, `table_ggx_E[1024]`, `table_ggx_Eavg[32]`, liées sur `@group(0) @binding(7)` dans `pathtrace.rs`).
- **Closures WGSL alignées sur Cycles** :
  - `BsdfSheen` (`kind=8u`) : LTC Zeltner 2022 (`bsdf_sheen.h`).
  - `BsdfToon` (`kind=9u`) : cône uniforme normalisé (`bsdf_toon.h`).
  - `BsdfAnisotropic` (`kind=10u`) : GGX anisotrope + compensation multi-diffusion Kulla-Conty (`bsdf_microfacet.h`), socket optionnel `Roughness` dans `tree.rs`.
  - `BsdfHair` (`kind=11u`) : réflexion `bsdf_hair_reflection_eval` (`bsdf_hair.h`), sockets optionnels `RoughnessU`/`RoughnessV` dans `tree.rs`.
  - `SubsurfaceScattering` (`kind=15u`) : réflectance diffuse semi-infinie Christensen-Burley (`falloff='BURLEY'`).
- **Rapport** : [`mapping/wave161_parity_report.json`](../mapping/wave161_parity_report.json) — **`6/6 PASS`** (`0` échec).

| Test | Blender 5.2.2 LTS | AETHER Vulkan | `max_err` | Tolérance |
| --- | --- | --- | --- | --- |
| `cycles_vulkan_sheen` | `[0.004826, 0.003016, 0.001810]` | `[0.004823, 0.003015, 0.001809]` | `2.90e-6` | `0.002` |
| `cycles_vulkan_toon` | `[1.365685, 0.682842, 0.341421]` | `[1.365685, 0.682842, 0.341421]` | `4.77e-8` | `0.01` |
| `cycles_vulkan_toon_grazing` | `[0, 0, 0]` | `[0, 0, 0]` | `0.0` | `1e-6` |
| `cycles_vulkan_anisotropic` (`UV_MAP` tangent) | `[7.526625, 5.606895, 3.713170]` | `[7.585122, 5.650476, 3.742035]` | `0.0585` | `0.08` |
| `cycles_vulkan_hair` | `[0.790783, 0.394972, 0.131564]` | `[0.801492, 0.400746, 0.133582]` | `0.0107` | `0.04` |
| `cycles_vulkan_sss` (`BURLEY`) | `[0.800000, 0.300000, 0.200000]` | `[0.800000, 0.300000, 0.1999999]` | `2.93e-7` | `0.01` |

- **Tests Cargo** : `cargo test -p aether_render --all-features --quiet` → **`19/19 PASS`**, `0` avertissement.
- **Note honnête** : en `ShaderNodeSubsurfaceScattering` `RANDOM_WALK` par défaut, Blender donne `[0.72941, 0.22412, 0.14572]` (pertes Fresnel internes non simulées par un profil semi-infini analytique) ; la comparaison explicite vérifie donc `falloff='BURLEY'`.
