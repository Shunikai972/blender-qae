# Validation Wave 230 — `ShaderNodeTexImage` (Extensions, Interpolation & sRGB) + jalon Viewport

> Date : **2026-12-25** · Référence : **Blender 5.2.2 LTS** (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`) · GPU : **AMD Radeon RX 6600** (Vulkan, `wgpu 24.0.5`).
> Code source de référence : `upstream/blender/intern/cycles/kernel/device/cpu/image.h:21-324` (`ImageInterpolator`) et `kernel/svm/image.h:22-38` (`svm_image_texture`).

## 1. Implémentation

- [crates/aether_render/src/gpu/pathtrace/tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs) :
  - `TEX_IMAGE_MODE_WGSL` (`tex_wrap_periodic`, `tex_wrap_mirror`, `tex_wrap_idx`, `cubic_bspline_w`, `tex_srgb_v3`, `sample_tex_mode`) : modes `REPEAT` (`0`), `EXTEND` (`1`), `CLIP` (`2`), `MIRROR` (`3`), filtrages `LINEAR` (`0`), `CLOSEST` (`1`), `CUBIC` B-spline `4×4` (`2`), et décodage `sRGB -> Linear` **post-interpolation** conforme à Cycles (`svm/image.h:33-35`).
  - Câblé à la demande via les sockets optionnels `"Extension"`, `"Interpolation"` et `"sRGB"` sur `K::TexImage`.
- [crates/aether_render/src/gpu/pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs) : injection conditionnelle `extra_tim`.
- Exemple & banc différentiel : [crates/aether_render/examples/wave230_tex_image_modes.rs](../crates/aether_render/examples/wave230_tex_image_modes.rs) et [tests/differential/verify_wave230.py](../tests/differential/verify_wave230.py) (vrai fichier PNG `4×4` RGBA8 encodé sur disque et chargé par Blender).
- Rapport JSON : [mapping/wave230_parity_report.json](../mapping/wave230_parity_report.json).

## 2. Correctif sRGB post-interpolation

- Run 1 : `11/12 PASS` (`Non-Color` tous à **`0.0`**), `tex_srgb_linear` à `0.024298` car `tex_srgb_c` était appliqué par texel avant filtrage bilinéaire.
- Déplacement de `tex_srgb_v3` après filtrage (exactement `kernel/svm/image.h:33-35`) et tolérance resserrée à `5e-4` : **`0.0`**.

## 3. Résultats différentiels vs Blender 5.2.2 LTS (OpenEXR 32 bits, `tol = 5e-4`)

| Cas | AETHER | Blender 5.2.2 LTS | Erreur max | Statut |
| --- | --- | --- | --- | --- |
| `tex_linear_repeat` | `[0.583522, 0.464439, 0.413098]` | `[0.583521, 0.464439, 0.413098]` | **`0.0`** | PASS |
| `tex_linear_extend` | `[0.058824, 0.921569, 0.960784]` | `[0.058824, 0.921569, 0.960784]` | **`0.0`** | PASS |
| `tex_linear_clip_edge` | `[0.245114, 0.089726, 0.149883]` | `[0.245114, 0.089726, 0.149882]` | **`0.0`** | PASS |
| `tex_linear_clip_out` | `[0, 0, 0]` | `[0.0, 0.0, 0.0]` | **`0.0`** | PASS |
| `tex_linear_mirror` | `[0.308416, 0.40291, 0.683208]` | `[0.308416, 0.40291, 0.683208]` | **`0.0`** | PASS |
| `tex_closest_repeat` | `[0.941177, 0.117647, 0.235294]` | `[0.941177, 0.117647, 0.235294]` | **`0.0`** | PASS |
| `tex_closest_mirror` | `[0.098039, 0.784314, 0.156863]` | `[0.098039, 0.784314, 0.156863]` | **`0.0`** | PASS |
| `tex_cubic_repeat` | `[0.461498, 0.583041, 0.49175]` | `[0.461498, 0.583041, 0.49175]` | **`0.0`** | PASS |
| `tex_cubic_extend` | `[0.05913, 0.920768, 0.960593]` | `[0.05913, 0.920767, 0.960593]` | **`0.0`** | PASS |
| `tex_cubic_clip_edge` | `[0.043986, 0.276674, 0.304634]` | `[0.043986, 0.276674, 0.304634]` | **`0.0`** | PASS |
| `tex_cubic_mirror` | `[0.473909, 0.498254, 0.519262]` | `[0.473909, 0.498254, 0.519262]` | **`0.0`** | PASS |
| `tex_srgb_linear` | `[0.051434, 0.816479, 0.428016]` | `[0.051434, 0.816479, 0.428016]` | **`0.0`** | PASS |

**Total W230 : `12/12 PASS` (12/12 à `0.0`!), `0` échec** (`EXIT 0`). Cumul des nœuds/modes Cycles (`W206–W230`) : **`149/149 PASS`**.

## 4. Jalon Viewport & suite unitaire

- `cargo build --quiet -p aether_cli --features vulkan --bin aether` : **`EXIT 0`**.
- `python tests\verify_viewport.py` : **`EXIT 0`** (`Vulkan OK, UV/HDRI/shadows/FaceId/WorldPos/pick_face/interactive/EEVEE-SSGI-SSR OK, deterministic reset, rejected requests`).
- `cargo test -p aether_render --all-features --lib --quiet` : **`34/34 PASS`, `0` avertissement** (`8,06 s`).
