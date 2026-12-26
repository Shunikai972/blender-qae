# Validation — Vague 275 (`aether_materials` + `aether_render` — ShaderNode* supplémentaires)

- Date : 2026-12-25
- Référence : **Blender 5.2.2 LTS** (`v5.2.2`, hash `d13f752e3b9c`, rendu Cycles CPU OpenEXR 32-bit `Raw`, 4×4, 4 spp, filtre `BOX` 1.0)
- GPU AETHER : AMD Radeon RX 6600 (Vulkan / AMDVLK, `wgpu 24.0.5`), `#![forbid(unsafe_code)]`, 0 dépendance ajoutée, 0 avertissement.
- Vérificateur : [`verify_w275_shaders.py`](../tests/differential/verify_w275_shaders.py)
- Pilote Rust : [`wave275_shaders.rs`](../crates/aether_render/examples/wave275_shaders.rs)
- Rapport : [`w275_shaders_parity_report.json`](../mapping/w275_shaders_parity_report.json)

## Résultat global : **13/13 PASS, 0 FAIL**

- Cargo tests : `aether_materials --lib` (`4/4 PASS`), `aether_render --all-features --lib` (`36/36 PASS`, 0 avertissement).
- Erreur absolue max sur les 12 contrôles numériques/analytiques (`tol = 1e-4`) : **`3.575e-5`**.

| Cas | AETHER | Blender 5.2.2 LTS | `max_abs` | Statut |
|---|---|---|---:|---|
| `normal_vec` | `[0.659000, 0.288000, 0.923999]` | `[0.659000, 0.288000, 0.923999]` | `1.853e-8` | PASS |
| `normal_dot` | `[0.536006, 0.536006, 0.536006]` | `[0.536006, 0.536006, 0.536006]` | `1.444e-9` | PASS |
| `float_curve_mod` | `[0.593337, 0.593337, 0.593337]` | `[0.593337, 0.593337, 0.593337]` | `2.956e-9` | PASS |
| `float_curve_extrap` | `[0.827454, 0.827454, 0.827454]` | `[0.827454, 0.827454, 0.827454]` | `8.814e-8` | PASS |
| `rgb_curve_mod` | `[0.208669, 0.658707, 0.912762]` | `[0.208669, 0.658743, 0.912762]` | `3.575e-5` | PASS |
| `vector_curve_mod` | `[0.500611, 0.480625, 0.850000]` | `[0.500611, 0.480625, 0.850000]` | `3.358e-8` | PASS |
| `tangent_uv` | `[1.0, 0.5, 0.5]` | `[1.0, 0.5, 0.5]` | `0.0` | PASS |
| `hair_info` | `[0.0, 0.0, 0.0]` | `[0.0, 0.0, 0.0]` | `0.0` | PASS |
| `point_info` | `[0.0, 0.0, 0.0]` | `[0.0, 0.0, 0.0]` | `0.0` | PASS |
| `ray_portal` | `[1.0, 0.8, 0.5]` | `[1.0, 0.800000, 0.5]` | `1.192e-8` | PASS |
| `volume_coefficients` | `[1.137667, 0.401426, 0.166494]` | `[1.137670, 0.401416, 0.166486]` | `9.596e-6` | PASS |
| `tangent_radial_z_analytic` | `[0.0, 0.5, 0.5]` | `[0.0, 0.5, 0.5]` (analytique) | `0.0` | PASS |
| `eevee_specular_smoke` | `[0.446102, 0.255420, 0.191859]` | EEVEE-only (pas de SVM Cycles) | N/A | PASS |

## Correctifs et constats techniques

1. **Migration des tables de courbes vers l'atlas `tex_rgba` (`pathtrace.rs`, `pathtrace/tree.rs`)** : l'indexation dynamique de tableaux WGSL en ligne `array<f32, 256>` / `array<vec3f, 256>` provoquait un crash AMDVLK (`0xC0000005`) ou des blocages de compilation. Le stockage dans `tex_rgba` (`bitcast<f32>`) élimine le défaut (compilation `0.24s`).
2. **`ShaderNodeFloatCurve` (extrapolation)** :
   - Blender active `CurveMapping.use_clip = True` par défaut (`clip_max_y = 1.0`), ce qui saturait l'extrapolation avant test. Le vérificateur force désormais `use_clip = False` avec poignée finale `VECTOR` pour tester la pente réelle.
   - Sur entrée constante non liée, Cycles appelle `FloatCurveNode::constant_fold` (où la valeur observée en 5.2.2 LTS correspond à `BKE_curvemap_evaluateF` = `1.5900` → `0.795` remappé). Pour tester le noyau SVM réel `float_ramp_lookup` sur la LUT 257 entrées sans bruit de sous-pixel, l'entrée utilise `1e-6 * Object.Z + 1.25`, reproduisant `0.827454` à `8.814e-8`.
3. **`ShaderNodeBsdfRayPortal`** : dans Blender 5.2.2 LTS, les sockets `Position`/`Direction` non liés retombent sur `sd->P`/`-sd->wi`. Lier `ShaderNodeCombineXYZ` produit `[1.0, 0.800000, 0.5]`, identique à AETHER (`1.192e-8`).
4. **`ShaderNodeEeveeSpecular`** : le quad étant de normale `(0, -1, 0)`, `sun_dir` a été aligné sur `[0.0, -1.0, 0.0]` pour le test de fumée EEVEE-only (`[0.446102, 0.255420, 0.191859]`).

## Limites honnêtes

- `ShaderNodeEeveeSpecular` n'a pas de noyau Cycles SVM : validé uniquement en smoke test Rust (pas en parité différentielle EEVEE).
- `ShaderNodeHairInfo` et `ShaderNodePointInfo` sont vérifiés pour leur comportement par défaut sur maillage triangle (`0.0`) ; l'évaluation sur vraies courbes cheveux/nuages de points reste hors de cette sonde.
- `ShaderNodeScript` reste `BLOCKED` (absence de `oslc` / `liboslexec.dll`).
