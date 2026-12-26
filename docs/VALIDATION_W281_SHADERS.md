# Validation — Vague 281 (`aether_materials` + `aether_render` — ShaderNode* résiduels)

- Date : 2026-12-25
- Référence : **Blender 5.2.2 LTS** (`v5.2.2`, hash `d13f752e3b9c`, rendu Cycles CPU OpenEXR 32-bit `Raw`, 4×4, 4 spp, filtre `BOX` 1.0, `fov = 0.05°`)
- GPU AETHER : AMD Radeon RX 6600 (Vulkan / AMDVLK, `wgpu 24.0.5`), `#![forbid(unsafe_code)]`, 0 dépendance ajoutée, 0 avertissement.
- Vérificateur : [`verify_w281_shaders.py`](../tests/differential/verify_w281_shaders.py)
- Pilote Rust : [`wave281_shaders.rs`](../crates/aether_render/examples/wave281_shaders.rs)
- Rapport : [`w281_shaders_parity_report.json`](../mapping/w281_shaders_parity_report.json)

## Résultat global : **16/16 PASS, 0 FAIL**

- Erreur absolue max sur les 15 contrôles numériques/analytiques (`tol = 1e-4`) : **`2.868e-5`**.

| Cas | AETHER | Blender 5.2.2 LTS | `max_abs` | Statut |
|---|---|---|---:|---|
| `lw_facing_025` | `[0.097555, ...]` | `[0.097564, ...]` | `8.644e-6` | PASS |
| `lw_facing_050` | `[0.185593, ...]` | `[0.185609, ...]` | `1.561e-5` | PASS |
| `lw_facing_080` | `[0.401446, ...]` | `[0.401474, ...]` | `2.868e-5` | PASS |
| `lw_fresnel_050` | `[0.114960, ...]` | `[0.114961, ...]` | `7.434e-7` | PASS |
| `checker_pos` | `[0.0, 0.0, 0.0]` | `[0.0, 0.0, 0.0]` | `0.0` | PASS |
| `checker_neg` | `[0.0, 0.0, 0.0]` | `[0.0, 0.0, 0.0]` | `0.0` | PASS |
| `checker_one` | `[1.0, 1.0, 1.0]` | `[1.0, 1.0, 1.0]` | `0.0` | PASS |
| `magic_d2` | `[0.289516, 0.958547, 0.770151]` | `[0.289515, 0.958547, 0.770151]` | `4.719e-7` | PASS |
| `magic_d5` | `[0.993331, 0.865644, 0.377026]` | `[0.993331, 0.865645, 0.377026]` | `2.434e-7` | PASS |
| `mix_rgb` | `[0.555, 0.305, 0.380]` | `[0.555, 0.305, 0.380]` | `2.523e-8` | PASS |
| `val_to_rgb` | `[0.612, 0.520, 0.352]` | `[0.612, 0.520, 0.352]` | `1.907e-8` | PASS |
| `combine_sep_xyz` | `[0.65, 0.65, 0.65]` | `[0.65, 0.65, 0.65]` | `2.384e-8` | PASS |
| `volume_info` | `[0.0, 0.0, 0.0]` | `[0.0, 0.0, 0.0]` | `0.0` | PASS |
| `particle_info` | `[0.0, 0.0, 0.0]` | `[0.0, 0.0, 0.0]` | `0.0` | PASS |
| `squeeze_glsl_formula` | `[0.586618, ...]` | `[0.586618, ...]` (GLSL EEVEE) | `2.103e-8` | PASS |
| `bsdf_metallic_smoke` | `[89.6638, 69.7151, 29.8579]` | GGX smoke (Cycles F82/IOR+Extinction) | N/A | PASS |

## Modifications effectuées

- [`crates/aether_materials/src/shader_graph.rs`](../crates/aether_materials/src/shader_graph.rs) : ajout des variantes `VolumeInfo` et `ParticleInfo`.
- [`crates/aether_render/src/gpu/pathtrace/tree.rs`](../crates/aether_render/src/gpu/pathtrace/tree.rs) :
  - `LayerWeight` : support complet de `Output Mode` (`0 = Facing`, `1 = Fresnel` via `fresnel_dielectric_cos` + `ri.backfacing`), `Blend` et socket `Normal` (`ri.incoming`).
  - `Squeeze` : support des sockets liés `Width` et `Center`.
  - `VolumeInfo` / `ParticleInfo` : valeurs par défaut `0.0` hors domaines volume/particules.

## Limites honnêtes

- `ShaderNodeSqueeze` est un nœud legacy EEVEE (`gpu_shader_material_squeeze.glsl`), ignoré par Cycles SVM (vérifié contre la formule GLSL officielle `1 / (1 + 2.71828183^-((v-c)*w))`).
- `ShaderNodeBsdfMetallic` côté AETHER utilise une BRDF GGX métallique ; les entrées physiques conducteur `IOR`/`Extinction`/F82 de Cycles restent hors périmètre.
- `ShaderNodeVolumeInfo` / `ShaderNodeParticleInfo` sont vérifiés en comportement par défaut sur maillage triangle (`0.0`).
- `ShaderNodeScript` reste `BLOCKED` (absence de `oslc` / `liboslexec.dll`). `ShaderNodeShaderToRGB`, `ShaderNodeOutputAOV`, `ShaderNodeOutputLineStyle` et `ShaderNodeUVAlongStroke` sont dépendants EEVEE/AOV/Freestyle.
