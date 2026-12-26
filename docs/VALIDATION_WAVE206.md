# Validation Wave 206 — Ports exacts Cycles `magic.h`, `brick.h`, `checker.h`, `wave.h` & parité 9 nœuds SVM

- **Date** : 2026-12-25
- **Référence** : Blender 5.2.2 LTS (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, Cycles CPU `OPEN_EXR` 32 bits `exr_codec='NONE'`, `17×17`, `fov=0.02°`, `BOX 1.0`, `use_adaptive_sampling=False`)
- **GPU** : AMD Radeon RX 6600 (Vulkan, `wgpu 24.0.5`)
- **Scope** : [procedural.wgsl](../crates/aether_render/src/gpu/pathtrace/procedural.wgsl), [tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs), [wave206_shader_nodes.rs](../crates/aether_render/examples/wave206_shader_nodes.rs), [verify_wave206.py](../tests/differential/verify_wave206.py)

## Changements

- Remplacement des approximations précédentes dans `procedural.wgsl` par les ports exacts Cycles 5.2.2 LTS (Apache-2.0) :
  - `magic` (`kernel/svm/magic.h:14-100`, `depth` `0..=10`, `fmod_tau` et socket optionnel `Distortion` défaut `1.0`).
  - `brick` (`kernel/svm/brick.h:14-111`, `brick_noise` exact entier non signé, défauts `offset=0.5/freq=2`, `width=0.5`, `row=0.25`, `mortar_smooth=0.1`).
  - `checker_exact` (`kernel/svm/checker.h:14-26`, décalage précision `(p + 1e-6) * 0.999999`, `abs(floor(p))`, parité `((x&1)==(y&1))==(z&1)`).
  - `wave_exact` (`kernel/svm/wave.h:15-77`, `BANDS X SIN`, `p.x * 20.0`, phase `-π/2`).

## Résultats (`mapping/wave206_parity_report.json`)

- `cargo test -p aether_render --all-features --lib --quiet` : **`28/28 PASS`**, `0` avertissement.
- **`python tests/differential/verify_wave206.py` : `9/9 PASS`** (`tol = 5e-4`, OpenEXR `32` bits)

| Nœud | Erreur max | Aether | Blender 5.2.2 LTS |
| --- | ---: | --- | --- |
| `tex_magic` | **`0.000132`** | `[0.008882, 0.496213, 0.198955]` | `[0.008892, 0.496081, 0.199063]` |
| `tex_brick` | **`0.0`** | `[0.735311, 0.241166, 0.232332]` | `[0.735311, 0.241166, 0.232332]` |
| `tex_checker` | **`0.0`** | `[1.0, 1.0, 1.0]` | `[1.0, 1.0, 1.0]` |
| `tex_wave` | **`0.000346`** | `[0.622068, 0.622068, 0.622068]` | `[0.621722, 0.621722, 0.621722]` |
| `hue_saturation` | **`0.0`** | `[0.6864, 0.88, 0.352]` | `[0.6864, 0.88, 0.352]` |
| `layer_weight_facing` | **`1e-6`** | `[0.268162, 0.268162, 0.268162]` | `[0.268163, 0.268163, 0.268163]` |
| `fresnel_15` | **`0.0`** | `[0.058031, 0.058031, 0.058031]` | `[0.058031, 0.058031, 0.058031]` |
| `blackbody_2800k` | **`0.0`** | `[1.876213, 0.818372, 0.218398]` | `[1.876213, 0.818372, 0.218398]` |
| `wavelength_550nm` | **`0.0`** | `[0.0, 0.574158, 0.0]` | `[0.0, 0.574158, 0.0]` |

## Limites connues

- `TexWave` avec `distortion != 0` utilise encore `noise3` au lieu de `noise_fbm` Cycles ; `TexGabor` exact en cours dans la vague 207.
