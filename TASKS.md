# Tâches — AETHER

## Mission hybride actuelle (26/12/2026)

- [x] Perception localisée source/évaluée et QA, matériaux, UV, textures, animation, particules, courbes, instances.
- [x] Rendu Cycles et mesures au pixel, association face/brin et AOV matériau, ambiguïtés explicites.
- [x] Corrections bornées, copie distincte, persistance de texture float exacte, réouverture et contrôle visuel.
- [x] Kit de lancement MCP local et guide français.
- [ ] Activation GUI volontaire de l’extension en lecture seule et essai sur une copie d’un actif de production.

Voir [détails](docs/AETHER_HYBRID_PERCEPTION.md). La liste de portage native ci-dessous demeure indépendante de ces résultats.


> Vague 254 (`crates/aether_render/` + `crates/aether_materials/` exclusif pendant Codex) · **`aether_render --all-features --lib` `36/36 PASS`** (`11,47 s`, `0` avertissement, `vulkan_submit_lock()`) · **`aether_materials --lib` `4/4 PASS`** · **`953/953`** contrôles dans **`148`** rapports AETHER (`0` échec) · `aether_cli --features vulkan` + `tests/verify_viewport.py` **`EXIT 0`** (`W254`).

## Terminé (vagues 225 → 249)
- [x] W225 (G-6) : `TexGabor` `2D`/`3D` `Value`/`Phase`/`Intensity`, `TexVoronoi` `2D` `Color`/`Position`, `TexWave` axes/anneaux (**`11/11 PASS`**).
- [x] W226 (G-6) : `TexWhiteNoise` `1D`–`4D` `Value`/`Color`, `TexVoronoi` `1D` 5 features, `TexNoise` `4D` `Color`+`Distortion` (**`10/10 PASS`**, `9/10` `0.0`).
- [x] W227 (G-6) : `TexVoronoi` `4D` 5 features + `Color`/`Position` (**`7/7 PASS`**).
- [x] W228 (G-6) : `TexVoronoi` fractal `3D` (`F1`/`F2`/`DTE`) + `TexNoise` `1D`/`2D` `Color`+`Distortion` (**`5/5 PASS`**).
- [x] W229 (G-6) : `TexVoronoi` fractal `1D`/`2D`/`4D` (`F1`/`F2`/`DTE`) + `3D` `Color`/`Position` (**`9/9 PASS`**).
- [x] W230 (G-6 + jalon) : `TexImage` `REPEAT`/`EXTEND`/`CLIP`/`MIRROR` + `LINEAR`/`CLOSEST`/`CUBIC` + `sRGB` post-interpolation (**`12/12 PASS` à `0.0`**), `aether_cli` + `verify_viewport.py` **`EXIT 0`**.
- [x] W231 (G-6) : `svm_vector_math` (11 ops) & `svm_math` (14 ops) (**`25/25 PASS` à `0.0`** en 1 seul dispatch Vulkan).
- [x] W232 (G-6 + jalon) : `VectorRotate` (5 modes + `Center` + `Invert`), `Combine/SeparateColor` (`HSV`/`HSL`), `MapRange` `FLOAT_VECTOR` (**`16/16 PASS`**, snapshot `w232` `0444`).
- [x] W233 (G-6) : `TexNoise` `1D`/`2D` 4 types fractals + `TexImage` `SPHERE`/`TUBE`/`BOX` triplanar (**`13/13 PASS`**, `12/13` `0.0`).
- [x] W234 (G-6) : ciel physique Hosek-Wilkie pur Rust ([sky_hosek.rs](crates/aether_render/src/sky_hosek.rs), **`6/6 PASS` à `0.0`**).
- [x] W235 (G-6) : ciel physique Nishita pur Rust `MULTIPLE_SCATTERING` + `SINGLE_SCATTERING` + disques solaires ([sky_nishita.rs](crates/aether_render/src/sky_nishita.rs), **`10/10 PASS`**, `max_rel <= 8,82e-6`).
- [x] W236 (G-6) : `TexEnvironment` `EQUIRECTANGULAR`/`MIRROR_BALL`, `TexVoronoi` fractal `SMOOTH_F1` `1D`–`3D`, `TexNoise` `Color`+`Distortion` 5 `noise_type` `1D`–`4D` (**`16/16 PASS`**, `1,13e-7`–`6,69e-5`).
- [x] W237 (G-6) : `Invert` (`Fac`), `Gamma` (`0`/négatifs), `BrightContrast`, `LightFalloff` (analytique `light_path.h`), `Blackbody`, `Wavelength`, `HueSaturation` (**`12/12 PASS`**, max `6,36e-6`).
- [x] W238 (jalon) : régressions `W197 6/6`, `W200 4/4` (`3,35 ms` / `298,6 FPS`), `W208 6/6`, **`133` / `838/838 PASS`**, cumul **`247/247`** Cycles, snapshot immuable `w238`.
- [x] W239 (G-6) : `Hosek-Wilkie` & `Nishita` MS/SS `bake_equirect` → `GpuEnvMap` CDF MIS path-tracé sur RX 6600 Vulkan (**`7/7 PASS`**, ombre `0.1129` vs `0.1140`).
- [x] W240 (G-6) : `NormalMap` 5 espaces + `Invert Green` + `strength` non borné, `RadialTiling` entier (`radial_tiling_shared.h:1082-1094`), `AmbientOcclusion` multi-échantillons (**`13/13 PASS`**, `0.0`–`3.71e-7` hors AO MC `3.17e-3`).
- [x] W241 (G-6) : `RadialTiling` chanfreiné (`0 < roundness < 1`) & fractionnaire (`roundness = 0`), `Wireframe` métrique demi-largeur exacte (**`15/15 PASS`**, `0.0`–`9.67e-7`).
- [x] W242 (G-6 + jalon) : `GpuLight::Sun` RGB (dur `0.000%`, doux `20°`, volumique `0.019%`) + guidage solaire Nishita `32 SPP` (`0.689%`, **`5/5 PASS`**), régressions `W197 6/6`, `W200 4/4` (`3,44 ms` / `290,7 FPS`), `W208 6/6`, **`137` / `878/878 PASS`**, snapshot immuable `w242`.
- [x] W244 (G-6) : `Bump` exact (`svm/displace.h:63-86` `1.21e-5`–`7.67e-5`), `trace_scene_local` + `AmbientOcclusion` `Only Local` (`0.0`), `BevelNormal` stratifié (`4.56e-3`, **`6/6 PASS`**).
- [x] W245 (G-6) : `VectorTransform` `WORLD ↔ CAMERA` (`3.91e-7`–`1.09e-6`) + `RadialTiling` fractionnaire arrondi intégral (`2.76e-7`–`1.14e-6`, **`14/14 PASS`**).
- [x] W246 (G-6) : LM-63 `.ies` pur Rust ([ies.rs](crates/aether_render/src/ies.rs)) + `IES_WGSL` zéro binding supplémentaire (`cpu_gpu=0.0` nadir, fix AMDVLK `atan2(0,0)`, **`6/6 PASS`**).
- [x] W247 (G-6 + jalon) : intégration héro simultanée 7 modules en 1 compute shader Vulkan (**`6/6 PASS`**, `1,81 M samples/s`), régressions `W197 6/6` (`4,05 M samples/s`), `W200 4/4` (`3,34 ms` / `299,7 FPS`), `W208 6/6`, **`141` / `910/910 PASS`**, snapshot immuable `w247`.
- [x] W248 (G-6) : `GpuLight::PointSphere`, `SpotSphere`, `AreaDisk` et `AreaEllipse` (**`5/5 PASS`**, `0.014%`–`0.120%`) + `aether_cli --features vulkan` + `verify_viewport.py` **`EXIT 0`**.
- [x] W249 (G-6 + jalon) : Urena 2013 rectangles sphériques (`0.464%` @ `16 SPP`) + `GpuLight::AreaRectSpread` (`0.002%`–`0.181%`, surface & volume, **`5/5 PASS`**), régressions `W197 6/6` (`Oren-Nayar 0.000174`), `W200 4/4` (`3,36 ms` / `297,3 FPS`), `W208 6/6`, **`143` / `920/920 PASS`**, snapshot immuable `w249`.
- [x] W250 (G-6) : `AreaDiskSpread` (`kind == 8u`), Fresnel `Coat` au demi-vecteur (`cos_lh`), MIS 2 stratégies GGX `Coat`, correctif double atténuation `Sheen`/`Coat` (`orig_thru_l`), **`5/5 PASS`** (`pbr_coat_point_sphere` `5.936% → 0.074%`).
- [x] W251 (G-6) : `Surface.is_pbr` activant le lobe spéculaire diélectrique 4% par défaut (`0.124%`) + audit 7 sockets `Principled BSDF` sous lumières rasantes (**`7/7 PASS`**, `0.061%`–`0.576%`).
- [x] W252 (G-6) : `Wireframe` `use_pixel_size = true` (`svm/wireframe.h:54-78`) + `MathClamp` `MINMAX`/`RANGE` (`0.000000`, **`8/8 PASS`**).
- [x] W253 (G-6) : `intersect_finite_light` + MIS GGX 2 stratégies étendu à `m_spec`/`d_spec` (`0.060%`–`0.158%` @ `rough=0.03–0.05`) + `fresnel_f82_Fss` exact sur `Thin Film` conducteur (`0.005%` centré, **`6/6 PASS`**).
- [x] W254 (G-6 + jalon) : `ShaderNodeKind::Raycast` (`svm/raycast.h:24-188`, 5 sorties `0.000000`–`0.000009`, **`7/7 PASS`**), 10 régressions (`W165`/`W166`/`W171`/`W193`/`W197`/`W200`/`W208`/`W247`–`W249` `RC=0`), `aether_cli --features vulkan` + `verify_viewport.py` **`EXIT 0`**, **`148` / `953/953 PASS`**, snapshot immuable `w254`.

## Ouvert
- [ ] Pont optionnel `Scene::evaluated_object_world_matrix` (à brancher quand Codex A2 R10 sera gelé).
- [ ] `OSL` (`BLOCKED` environnement : `oslc` / `liboslexec.dll` absents sur Windows GNU) & compilation `upstream/blender` (MSVC absent).
- [ ] Consolidation post-Codex A1–A6 (`cargo test --workspace`, `tools/audit_operators.py`, `tools/aether_mapper.py`).

> Mise à jour du 26/12 : extension 1.0.8 installée et pont GUI lecture seule réel testé sur un cube dans le profil habituel. Test sur actif de production toujours à faire.
