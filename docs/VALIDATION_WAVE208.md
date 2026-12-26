# Validation — Wave 208 (Export OpenEXR 2.0 MultiLayer AOV + Cryptomatte round-trip Blender 5.2.2 LTS)

> **Date** : 2026-12-25 · **Référence** : Blender `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`) · **GPU** : AMD Radeon RX 6600 (Vulkan, `wgpu 24.0.5`).

## 1. Livrables

- [exr_multilayer.rs](../crates/aether_render/src/exr_multilayer.rs) (`#![forbid(unsafe_code)]`, **0 dépendance externe**, exporté dans [lib.rs](../crates/aether_render/src/lib.rs)) :
  - Encodeur pur Rust **OpenEXR 2.0 single-part scanline `FLOAT` 32 bits non compressé** (ordre alphabétique `chlist`, `NO_COMPRESSION`, conservation bit-à-bit IEEE-754 des IDs Cryptomatte).
  - `cryptomatte_header_attrs(layer_name, manifest_json)` générant les 4 attributs standards Cryptomatte 1.0 (`cryptomatte/<key7>/{conversion,hash,manifest,name}` avec `MurmurHash3_32` seed `0` + `>> 4`).
- [wave208_exr_cryptomatte_roundtrip.rs](../crates/aether_render/examples/wave208_exr_cryptomatte_roundtrip.rs) : rendu GPU RX 6600 W202 (`64×36`, `32 SPP`) exportant **20 canaux** (`R, G, B`, `Depth.Z`, `Vector.X/Y/Z/W`, `CryptoObject00..02.RGBA`) + manifeste JSON.
- [verify_wave208.py](../tests/differential/verify_wave208.py) & [wave208_parity_report.json](../mapping/wave208_parity_report.json) : ouverture directe du `.exr` AETHER dans **Blender 5.2.2 LTS** (`bpy.data.images.load` + `CompositorNodeImage` + **vrai `CompositorNodeCryptomatteV2`** pour `"HeroCube"` et `"BgWall"`).

## 2. Diagnostic & correction réelle découverte par le test Blender

- **Bug découvert avec `Vector.X/Y` (2 canaux)** : lorsque le fichier EXR n'exposait que `Vector.X` et `Vector.Y`, la chaîne `CompositorNodeImage → CompositorNodeOutputFile` de Blender 5.2.2 LTS produisait des valeurs corrompues (`9.697e+27`, `3.015e+32` = fragment de pointeur Windows x64 `0x00007ff6_756dd306`) bien que le fichier brut ne contînt que `17.156` max.
- **Correction** : émission du layout **Cycles 4 canaux** (`Vector.X, Vector.Y, Vector.Z, Vector.W`, avec `Z/W = -mv`) → erreur tombée de **`3.01e+32`** à **`4.99e-7`** (arrondi décimal JSON `f32`).

## 3. Résultats vérifiés

- `cargo test -p aether_render --all-features --lib --quiet` : **`29/29 PASS`** (`8,01 s`, **`0` avertissement**).
- `aether_cli --features vulkan` + `python tests/verify_viewport.py` (`task-8744`) : **`EXIT 0`** (`E0057` A6 résolu dans `aether_mcp`).
- `python tests/differential/verify_wave208.py` : **`6/6 PASS`** :

| Test | `max_err` | Tolérance | Statut |
| --- | ---: | ---: | --- |
| `blender_exr_load_dimensions` (`64×36`) | `0.0` | `0.0` | PASS |
| `blender_compositor_rgb_lossless` (`Combined`) | `4.19e-7` | `1e-6` | PASS |
| `blender_compositor_depth_and_mv_lossless` (`Depth.Z`, `Vector.XYZW`) | `4.99e-7` | `1e-6` | PASS |
| `blender_cryptomatte_v2_matte_roundtrip` (`HeroCube` + `BgWall`) | **`0.0`** | `1e-6` | PASS |
| `exr_cryptomatte_manifest_attr_exact` (`cryptomatte/3ae39a5/*`) | **`0.0`** | `0.0` | PASS |
| `blender_compositor_layers_and_channels_present` (`20` canaux, `6` sockets) | **`0.0`** | `0.0` | PASS |

- Recomptage disque des rapports non-Codex : **`109` rapports, `588/588 PASS`, `0` échec**.
