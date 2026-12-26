# Validation Wave 202 — `Cryptomatte` exact Cycles (`MurmurHash3_32`) + `Object Motion Blur` & `Motion Vectors`

- **Date** : 2026-12-25
- **Référence** : Blender 5.2.2 LTS (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`, Cycles CPU `OPEN_EXR_MULTILAYER` `exr_codec='NONE'`, `use_adaptive_sampling=False`, `BOX 1.0`)
- **GPU** : AMD Radeon RX 6600 (Vulkan, `wgpu 24.0.5`)
- **Scope** : [cryptomatte.rs](../crates/aether_render/src/gpu/cryptomatte.rs) (`#![forbid(unsafe_code)]`), `pub mod cryptomatte;` dans [gpu.rs](../crates/aether_render/src/gpu.rs), [wave202_cryptomatte_motion_blur.rs](../crates/aether_render/examples/wave202_cryptomatte_motion_blur.rs), [verify_wave202.py](../tests/differential/verify_wave202.py)

## Implémentation

- Port exact de `util_murmur_hash3` et `util_hash_to_float` depuis `upstream/blender/intern/cycles/util/murmurhash.cpp` (Apache-2.0) + générateur de manifeste JSON Cryptomatte 1.0 (`cryptomatte_manifest_json`).
- Passe compute Vulkan autonome (`MOTION_CRYPTO_WGSL`) avec BVH local par objet (`bvh_cursor` correctement appliqué aux nœuds internes `count == 0`), interpolation rigide TRS (`mix` translation + `slerp` quaternion) sur l'obturateur `t ∈ [0, shutter]`, accumulation/tri exact `film_write_cryptomatte_slots` / `film_sort_cryptomatte_slots` (`12` slots = `3` rangs `CryptoObject00..02`), flou de mouvement objet/caméra réel et vecteurs de mouvement combinés en pixels.
- Correctifs appliqués pendant la validation :
  - Mot-clé réservé WGSL `meta` renommé en `ranges`.
  - Bug réel détecté par le test différentiel Blender : `bvh_cursor` manquant sur `nd.left_or_first` des nœuds internes du 2ᵉ objet (`BgWall` testait ses triangles contre l'AABB de `HeroCube`). Corrigé en 1 ligne.
  - Blender 5.2.2 LTS : `media_type = 'MULTI_LAYER_IMAGE'` requis avant `file_format = 'OPEN_EXR_MULTILAYER'` ; lecteur OpenEXR MultiPart stdlib Python ajouté dans `verify_wave202.py`.

## Résultats (`mapping/wave202_parity_report.json`)

- `cargo test -p aether_render --all-features --lib --quiet` : **`27/27 PASS`**, `0` avertissement (`6.10 s`).
- **`python tests/differential/verify_wave202.py` : `4/4 PASS`**

| Test | Erreur max | Tolérance | Notes |
| --- | ---: | ---: | --- |
| `cryptomatte_murmurhash3_manifest_exact` | **`0.0`** | `0.0` | `11/11` noms bit-exacts (`HeroCube`, `BgWall`, `Cube`, `Suzanne_01`, `aether.armor.left`, `unicode_é_π`, `x`, `ab`, `abc`, `abcd`, `abcde`) |
| `cryptomatte_static_coverage` | **`0.0`** | `0.02` | Bit-exact sur `CryptoObject00` |
| `cryptomatte_object_motion_blur_coverage` | **`0.015625`** | `0.06` | Quantisation MC (`x=32`: `0.156250 == 0.156250`, `x=48`: `0.500000 == 0.500000`) |
| `object_motion_vector_px` | **`0.0`** | `0.5` | `+25.7341` Aether vs `-25.7341` Cycles `Vector.Z` (`current_px - next_px`) |
