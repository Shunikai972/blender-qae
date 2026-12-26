# Validation Wave 216 — Ciel physique Preetham, `TexNoise` distortion, `TexWave` detail & `Mapping` complet

- **Référence Blender** : `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, Cycles CPU, OpenEXR 32 bits, `BOX`, `use_adaptive_sampling = False`).
- **Implémentation** : helpers WGSL à la demande hors `procedural.wgsl` (`SKY_PREETHAM_WGSL`, `NOISE_DIST_WGSL`, `WAVE_DETAIL_WGSL`, `MAPPING_MODES_WGSL`) dans [tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs) et [pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs) — préservation du cache AMDVLK et des signatures existantes. Correction exacte `svm/sky.h:59` : `sky_radiance_preetham` ne normalise pas `dir` avant `acosf(dir.z)`.
- **Vérification différentielle** : [wave216_sky_and_modes.rs](../crates/aether_render/examples/wave216_sky_and_modes.rs) + [verify_wave216.py](../tests/differential/verify_wave216.py) → [wave216_parity_report.json](../mapping/wave216_parity_report.json) (**`7/7 PASS`, `tol = 5e-4`, `EXIT 0`**) :
  - `sky_preetham_zenith` : **`1e-6`** (`[0.528370, 0.695721, 1.139549]` vs `[0.528369, 0.695721, 1.139549]`).
  - `sky_preetham_horizon` : **`1e-6`** (`[0.678918, 0.829378, 1.140729]` vs `[0.678917, 0.829377, 1.140729]`).
  - `noise_distorted_3d` : **`2.4e-5`** (`Detail=3.5, Roughness=0.55, Lacunarity=2.1, Distortion=1.2`).
  - `wave_bands_detail` : **`6.5e-5`** (`Detail=3.5, Detail Scale=1.8, Detail Roughness=0.65`).
  - `mapping_texture` : **`1.0e-5`** · `mapping_vector` : **`1.0e-5`** · `mapping_normal` : **`3.0e-6`**.
- **Cumul nœuds/modes procéduraux Cycles (`W206 + W207 + W210 + W215 + W216`)** : **`39/39 PASS`**.
- **Suite lib** : `cargo test -p aether_render --all-features --lib --quiet` → **`31/31 PASS` (`7,92 s`, `0` avertissement)**.
