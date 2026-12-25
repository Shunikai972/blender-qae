# Tâches — AETHER

> Vague 166 · **`193/193`** Cargo défaut · **`208/208`** `--all-features` (`target/clean_verify`, `0` avertissement) · **`471/471`** contrôles dans **`80`** rapports (`0` échec) · **`2 439 / 2 499`** opérateurs routés (**`2 201`** natifs).

## Terminé (vagues 150 → 163)
- [x] W150–W160 : SSGI + sonde L1 SH + `IrradianceVolume` + `SSR` + sélecteur `EEVEE SSGI+SSR` live UI, `VtDictionary` USDC `tid=31`, Alembic `PolyMesh`/`POLY`/`NURBS`/`Xform`, parité Cycles `Emission`/`ZeroEmission`/`VolumeAbsorption`/`VolumeScatter`/`Refraction`/`Glass`/`Transparent`/`MixShader`/`AddShader`/`Translucent`/`MetalMirror`, `+317` opérateurs natifs.
- [x] W161 : Tables exactes `shader.tables` (Apache-2.0) et closures Cycles WGSL (`Sheen` LTC `2.90e-6`, `Toon` `4.77e-8`, `Toon grazing` `0.0`, `Anisotropic` GGX+Kulla-Conty MS `UV_MAP` `0.0585`, `Hair` `0.0107`, `Burley SSS` `2.93e-7`, `verify_wave161.py` **`6/6 PASS`**).
- [x] W162 : `ops_wave162.rs` (`48` ops, `WAVE98_REFUSED_OPERATORS` vidé), test synthétique `.knots` Alembic, support `Tree_float_5_4_3_HalfFloat` Blosc1 sur le vrai `tests/ref_smoke_522.vdb` (`aether_io` **`50/50 PASS`**).
- [x] W163 : `ops_wave163.rs` (`42` ops non modaux), correction `w98_refused - extra_waves` dans `audit_operators.py`, `routed = 2 439`, `described_native = 2 201`, recompilation complète propre `task-6707` (`193/193`, `208/208`, `demo`, Vulkan, `verify_viewport.py`, `inspect-blend`, `check_blender_build.py`, EXIT `0`).
- [x] W164 : transport Monte Carlo **Cycles `RANDOM_WALK` SSS** (d'Eon 2016 + Henyey-Greenstein 3D `256` rebonds + Fresnel `IOR=1.4`, `verify_wave164.py` **`2/2 PASS`**).
- [x] W165 : traçage 3D faces opposées (`trace_scene`) paroi fine rétro-éclairée `0.15 m` (`0.0250`), Clearcoat GGX (`0.000311`, filtre `BOX`), Transmission `IOR=1.5` (`0.0125`), `verify_wave165.py` **`3/3 PASS`**.
- [x] W166 : `Coat Tint` Beer (`0.0186`), `Specular IOR Level = 0.0` (`1.22e-6`), `Subsurface Weight = 0.5` (`0.0103`), `verify_wave166.py` **`3/3 PASS`**, non-régression `W165`/`W164`/`W161`/`W155`/`W156`/`W159`/`W160`/`W117`.

## Ouvert (hors périmètre headless ou extensions lourdes)
- [ ] `238` opérateurs modaux/GUI/viewport/drag/box/circle/lasso/XR/menus/vidéo refusés + `60` OS/réseau/marketplace/eyedroppers non routés.
- [ ] Transport Fresnel interne `RANDOM_WALK` SSS, MIS multi-rebonds et sous-lobes complets Principled BSDF Cycles.
- [ ] Volumétrie multi-passes et débruitage temporel EEVEE Next dans l'UI live.
- [ ] Codecs Blosc2 / OpenVDB v3 (non requis par Blender 5.2.2 LTS qui écrit Blosc1).
