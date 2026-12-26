# Validation Wave 203 — `Principled Hair BSDF` (Huang et al. 2022) vs Blender 5.2.2 LTS Cycles

- **Date** : 2026-12-25
- **Référence** : Blender 5.2.2 LTS (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, `ShaderNodeBsdfHairPrincipled`, `model = 'HUANG'`, `use_adaptive_sampling = False`, `BOX 1.0`)
- **GPU** : AMD Radeon RX 6600 (Vulkan, `wgpu 24.0.5`)
- **Scope** : [pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs) (`surface.kind == 17u`), [tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs) (sockets optionnels non cassants sur `K::BsdfHair`), [wave203_cycles_huang_hair.rs](../crates/aether_render/examples/wave203_cycles_huang_hair.rs), [verify_wave203.py](../tests/differential/verify_wave203.py)

## Implémentation

- Port exact de `upstream/blender/intern/cycles/kernel/closure/bsdf_principled_hair_huang.h` (Apache-2.0) :
  - Lobe `R` par quadrature de Simpson 1/3 composite, lobes `TT` et `TRT` par Monte Carlo–Simpson (GGX VNDF Heitz 2018), queue `TRRT+` en série géométrique avec `M_1_2PI_F * M_2_PI_F = 1 / π² = 0.101321184`, et compensation d'énergie 3D sur les tables `ggx_glass_E` / `ggx_glass_inv_E` déjà chargées dans `cycles_lut`.
  - Échantillonnage d'importance `huang_setup` + `R`/`TT`/`TRT`/`TRRT+` complet pour rebonds indirects HDRI.
  - Les 3 paramétrisations (`COLOR`, `MELANIN` + `Tint`, `ABSORPTION`), `Roughness`, `Aspect Ratio`, `IOR`, `Offset` (cuticle tilt), `R`/`TT`/`TRT` modulation, et `Tangent`.
  - Sûreté AMDVLK : **zéro `sinh()`**, **zéro indexation dynamique de petit tableau local**.
- Correctifs appliqués pendant la validation :
  - `used.insert("Hair Model")` ajouté dans `tree.rs`.
  - Facteur `M_1_2PI_F * M_2_PI_F = 0.101321184` rétabli sur `TRRT+` (`0.047311 → 0.000639`).
  - `verify_wave203.py` : `hair.inputs[4]` est un vecteur 3D (non 4D), `hair.inputs[5]` (`Aspect Ratio`) fixé explicitement à `1.0` (défaut Blender `0.85`).

## Résultats (`mapping/wave203_parity_report.json`)

- `cargo test -p aether_render --all-features --lib --quiet` : **`27/27 PASS`**, `0` avertissement.
- **`python tests/differential/verify_wave203.py` : `3/3 PASS`**

| Test | Erreur max | Tolérance | Aether | Blender 5.2.2 LTS |
| --- | ---: | ---: | --- | --- |
| `huang_color_sun` | **`0.000639`** | `0.03` | `[0.064809, 0.058085, 0.049268]` | `[0.064170, 0.057486, 0.048771]` |
| `huang_melanin_hdri` | **`0.003326`** | `0.04` | `[0.576431, 0.336962, 0.112121]` | `[0.573105, 0.334244, 0.110489]` |
| `huang_absorption_backlit_point` | **`0.001316`** | `0.03` | `[0.525280, 0.247246, 0.053249]` | `[0.525604, 0.246609, 0.051933]` |

## Limites connues

- Sections elliptiques `Aspect Ratio != 1.0` implémentées dans les formules WGSL mais à valider séparément sur courbes (`PRIMITIVE_CURVE`).
