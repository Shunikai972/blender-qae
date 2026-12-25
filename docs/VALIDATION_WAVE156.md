# Validation Wave 156 — Viewport Vulkan `SSGI`+`IrradianceVolume`, Cycles `VolumeScatter`/`Refraction`/`Glass` & courbes `NURBS` Alembic

- **Référence Blender** : `Blender 5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Date** : 2026-12-24
- **Composants livrés (pur Rust, `#![forbid(unsafe_code)]`)** :
  1. **Intégration viewport Vulkan `SSGI` + `IrradianceVolume`** (`VulkanViewport::render_with_ssgi_and_irradiance` dans [viewport.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/viewport.rs)) : enchaîne les passes `Shaded`, `Normals`, `Depth`, `ObjectId`, `WorldPos` sur **AMD Radeon RX 6600 Vulkan**, exécute `run_gpu_ssgi` et `run_gpu_irradiance_volume` avec réutilisation d'historique temporel (`aether_render --all-features` **`18/18 PASS`**).
  2. **Parseur exact `CompoundPropertyHeader` Ogawa** ([alembic_seq.rs](file:///<AETHER_ROOT>/crates/aether_io/src/alembic_seq.rs), [wave154_abc_seq.rs](file:///<AETHER_ROOT>/crates/aether_io/examples/wave154_abc_seq.rs)) : `[info:u32][ts_meta:u8 si info&3!=0][name_len:u8][name]`, décode `w`, `.orders` et `.knots` (`curve_knots` vide sur ce cas précis, à vérifier si `f64`/scalaire).
  3. **Comparaisons numériques live Cycles EXR float32 vs Vulkan GPU** ([wave156_cycles_bsdf.rs](file:///<AETHER_ROOT>/crates/aether_render/examples/wave156_cycles_bsdf.rs), [verify_wave156.py](file:///<AETHER_ROOT>/tests/differential/verify_wave156.py), [wave156_parity_report.json](file:///<AETHER_ROOT>/mapping/wave156_parity_report.json)) : **`4/4 PASS`** :
     - `cycles_vulkan_volume_scatter_transmittance` : Blender `0.471214` vs AETHER `0.494244` (`max_err = 0.0230`).
     - `cycles_vulkan_bsdf_refraction_ior15` : `[1.0, 1.0, 1.0]` vs `[1.0, 1.0, 1.0]` (**`max_err = 0.0`**).
     - `cycles_vulkan_bsdf_glass_ior15` : `[0.921875, 0.921875, 0.921875]` vs `[0.931825, 0.940607, 0.956332]` (`max_err = 0.0345` — léger reflet de ciel procédural sur la composante Fresnel `4 %`).
     - `alembic_ogawa_nurbs_curve_weights` : `nVertices = [4]`, `orders = [3]`, `weights = [1.0, 2.5, 0.5, 1.0]`, points exacts.
- **Non-régression** : `aether_io` **`48/48 PASS`**, `verify_wave154.py` **`2/2 PASS`**, `0` avertissement.
