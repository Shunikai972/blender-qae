# Validation Wave 160 — Sélecteur `EEVEE SSGI+SSR` dans `viewport.html` & parité Cycles `AddShader`, `ZeroEmission`, `BsdfTranslucent`

- **Référence Blender** : `Blender 5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Date** : 2026-12-24
- **Composants livrés** :
  1. Option `<option value="7">EEVEE SSGI+SSR</option>` câblée vers `/api/view_eevee/...` dans [viewport.html](file:///<AETHER_ROOT>/crates/aether_ui/src/viewport.html), revalidée après rebuild Vulkan par [verify_viewport.py](file:///<AETHER_ROOT>/tests/verify_viewport.py) (`EEVEE-SSGI-SSR OK`, `0` avertissement).
  2. Comparaisons numériques live Cycles EXR float32 vs Vulkan GPU ([wave160_cycles_add.rs](file:///<AETHER_ROOT>/crates/aether_render/examples/wave160_cycles_add.rs), [verify_wave160.py](file:///<AETHER_ROOT>/tests/differential/verify_wave160.py), [wave160_parity_report.json](file:///<AETHER_ROOT>/mapping/wave160_parity_report.json)) : **`3/3 PASS`** :
     - `cycles_vulkan_add_em` (`AddShader` via `weight = 2.0`) : `[0.5, 0.7, 0.3]` vs `[0.5328, 0.6672, 0.2891]`, **`max_err = 0.0328`**.
     - `cycles_vulkan_zero_em` : `[0.0, 0.0, 0.0]` vs `[0.0, 0.0, 0.0]`, **`max_err = 0.0`**.
     - `cycles_vulkan_translucent` (`[0.8, 0.4, 0.2]` rétro-éclairé) : `[0.5902, 0.2940, 0.1467]` vs `[0.6250, 0.3125, 0.1562]`, **`max_err = 0.0348`**.
