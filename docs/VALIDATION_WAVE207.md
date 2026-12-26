# Validation Wave 207 — Ports exacts Cycles `TexNoise` FBM, `TexWave` distordu, `TexVoronoi` F1, `TexWhiteNoise`, `TexGabor` 2D

- **Date** : 2026-12-25
- **Référence** : Blender 5.2.2 LTS (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, Cycles CPU `OPEN_EXR` 32 bits `exr_codec='NONE'`, `17×17`, `fov=0.02°`, `BOX 1.0`, `use_adaptive_sampling=False`)
- **GPU** : AMD Radeon RX 6600 (Vulkan, `wgpu 24.0.5`)
- **Scope** : [procedural.wgsl](../crates/aether_render/src/gpu/pathtrace/procedural.wgsl), [tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs), [wave207_cycles_noise_suite.rs](../crates/aether_render/examples/wave207_cycles_noise_suite.rs), [verify_wave207.py](../tests/differential/verify_wave207.py)

## Changements

- Ports exacts Cycles 5.2.2 LTS (Apache-2.0) dans `procedural.wgsl` :
  - **Jenkins Lookup3** (`util/hash.h:82-230, 328-332`) : `hash_uint3`, `hash_float3_to_float`, `hash_float3_to_float2`.
  - **PCG3D signé** (`util/hash.h:50-61, 248-253`) : `hash_int3_to_float3` avec **décalage arithmétique signé `vec3i >> 16u`** (corrigé depuis `vec3u`).
  - **`perlin_3d` / `snoise_3d` / `noise_fbm`** (`svm/noise.h`, `svm/fractal_noise.h`) : branché à `TexNoise` et au terme de distorsion de `TexWave`.
  - **`voronoi`** (`svm/voronoi.h`) : 3D Euclidean F1 exact sans plafond `1.0`.
  - **`gabor_2d`** (`svm/gabor.h:63-186, 305-359`) : phaseur complexe gaussien fenêtré Hann, `IMPULSES_COUNT = 8`, facteur `norm_fac = 6.0` (`6.0 * sqrt(8 * 0.5 * 0.25) = 6.0`, corrigé depuis `6.0 * sqrt(2.0)`), sockets optionnels `Frequency` (`2.0`) et `Anisotropy` (`1.0`).

## Résultats (`mapping/wave207_parity_report.json`)

- `cargo test -p aether_render --all-features --lib --quiet` : **`28/28 PASS`**, `0` avertissement (`23.78 s`).
- **`python tests/differential/verify_wave207.py` : `5/5 PASS`** (`tol = 5e-4`, OpenEXR `32` bits)

| Nœud | Erreur max | Aether | Blender 5.2.2 LTS |
| --- | ---: | --- | --- |
| `tex_noise` | **`1.8e-5`** | `[0.432605, 0.432605, 0.432605]` | `[0.432623, 0.432623, 0.432623]` |
| `tex_wave_distorted` | **`1.5e-5`** | `[0.529956, 0.529956, 0.529956]` | `[0.529971, 0.529971, 0.529971]` |
| `tex_voronoi_f1` | **`1.5e-5`** | `[0.739772, 0.739772, 0.739772]` | `[0.739787, 0.739787, 0.739787]` |
| `tex_white_noise` | **`0.0`** | `[0.966164, 0.966164, 0.966164]` | `[0.966164, 0.966164, 0.966164]` |
| `tex_gabor_2d` | **`2.9e-5`** | `[0.412631, 0.412631, 0.412631]` | `[0.41266, 0.41266, 0.41266]` |

- `TexWhiteNoise` vérifié sur le vecteur dyadique exact `(0.25, 0.5, 0.75)` pour éviter l'avalanche de hachage liée aux ULP d'intersection de rayon.
- Cumul **W206 + W207** : **14/14** nœuds procéduraux/utilitaires Cycles vérifiés `<= 3.5e-4`.
