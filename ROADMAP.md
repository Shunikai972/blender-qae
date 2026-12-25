# Feuille de route — AETHER

> Vague 166 · **`160/200`** critères `PARITY_VERIFIED` (`80 %`) · **`40`** `TESTED` · **`0`** `BLOCKED` · **`2 439 / 2 499`** opérateurs routés (**`97,6 %`**) · **`2 201`** natifs (**`88,1 %`**) · **`80`** rapports **`471/471 PASS`**.

- [x] Phases 0–8 (socle Blender 5.2.2 LTS, cartographie, BMesh, 83/83 modificateurs, 564/564 nœuds, RNA 4 012/76 856, `.blend` autonome, GPU Vulkan wgpu, I/O FBX/USDC/Alembic/OpenVDB/OpenEXR deep/glTF, MCP pur Rust) — validées par `77` rapports (`463/463 PASS`).
- [x] Vagues 150–163 : pipeline live HTTP + sélecteur `viewport.html` EEVEE (`SSGI`+`SSR`+`IrradianceVolume`), `VtDictionary` USDC `tid=31`, `+407` opérateurs natifs depuis vague 149 (`2 201`), OBJ/SVG/SRT, Alembic `PolyMesh`/`POLY`/`NURBS`/`Xform` + test `.knots` synthétique, `ref_smoke_522.vdb` Blosc1 `HalfFloat`, parité Cycles (`Emission`, `ZeroEmission`, `VolumeAbsorption`, `VolumeScatter`, `Refraction`, `Glass`, `Transparent`, `MixShader`, `AddShader`, `Translucent`, `MetalMirror`, `Sheen` LTC, `Toon`, `Anisotropic` GGX+MS, `Hair`, `Burley SSS`), recompilation propre `208/208`.
- [ ] Chantiers lourds restants : `RANDOM_WALK` SSS, MIS multi-rebonds Cycles, volumétrie/débruitage temporel EEVEE Next UI live, quad-remesh dédié, Blosc2/OpenVDB v3, et reliquat modal/GUI/OS/réseau (`238` refusés + `60` non routés).
