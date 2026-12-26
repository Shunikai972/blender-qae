# Validation — Vague 271 (`aether_compositor` — Parité Compositor Blender 5.2.2 LTS)

- Date : 2026-12-25
- Référence : Blender 5.2.2 LTS (`v5.2.2`, hash `d13f752e3b9c`, rendu headless Cycles CPU `compositor_device = 'CPU'`, OpenEXR 32-bit RGBA `Raw`)
- Mode : pur Rust (`#![forbid(unsafe_code)]`), zéro dépendance Cargo ajoutée, build isolé `--target-dir target/sub_comp`, 0 avertissement.
- Sources lues : `upstream/blender/source/blender/nodes/composite/nodes/*.cc`, `upstream/blender/source/blender/compositor/algorithms/intern/*.cc`, `upstream/blender/source/blender/compositor/cached_resources/intern/*.cc`, `upstream/blender/source/blender/blenlib/intern/{math_filter,math_color,math_interp}.cc`.

## Modules ajoutés (`crates/aether_compositor/src/`)

| Module | Nœuds couverts | Script de vérification | Rapport | Résultat |
|---|---|---|---|---|
| `blender_ops_w271_a.rs` | `CompositorNodeBlur` (`Flat`/`Tent` sep & 2D, `Quadratic` 2D, `Cubic` sep, `Gaussian`, `Fast Gaussian` Direct/Deriche/Van Vliet), `CompositorNodeConvolve` (Float norm/unnorm, Color norm), `CompositorNodeBilateralblur`, `CompositorNodeMaskToSDF` (1+JFA), `CompositorNodeZcombine` (non-AA image + depth) | `tests/differential/verify_w271_a.py` | `mapping/w271_a_parity_report.json` | **18/18 PASS**, err max `4.86e-7` (`tol = 3e-6`) |
| `blender_ops_w271_b.rs` | `CompositorNodeChannelMatte` (`RGB`/`HSV`/`YUV`/`YCbCr` BT.709, `Max`/`Single`), `CompositorNodeChromaMatte`, `CompositorNodeColorMatte`, `CompositorNodeColorSpill` (`Average`/`Single`, `Spill Strength`), `CompositorNodeDiffMatte`, `CompositorNodeDistanceMatte` (`RGB`/`YCC`), `CompositorNodeNormalize` (`[-10000, 10000]`), `CompositorNodeConvertColorSpace` (`Linear Rec.709` ↔ `sRGB`), `CompositorNodeConvertToDisplay` (`sRGB` / `Standard`) | `tests/differential/verify_w271_b.py` | `mapping/w271_b_parity_report.json` | **19/19 PASS** (`tol = 3e-6` algébriques ; `1e-5` `lin→sRGB`) + **2 cas OCIO SSE2 caractérisés** |
| `blender_ops_w271_c.rs` | `CompositorNodeKuwahara` (`Classic` & `Anisotropic`), `CompositorNodeBokehImage` (512×512 intégral, 262 144 px), `CompositorNodeBokehBlur`, `CompositorNodeLensdist` (`Horizontal`, `Radial`, `Fit`), `CompositorNodeScale` / `Rotate` / `Transform` (`Nearest`/`Bilinear`, `Clip`/`Repeat`/`Extend`), `CompositorNodeTonemap` (`Rh Simple`, `R/D Photoreceptor` auto/fixed), `CompositorNodeMapUV`, `CompositorNodeDoubleEdgeMask` (open/closed) | `tests/differential/verify_w271_c.py` | `mapping/w271_c_parity_report.json` | **19/19 PASS**, err max `3.10e-7` (`bokeh_image_512` : **`0.0` exact**), `tol = 3e-6` |
| `blender_ops_w271_smaa.rs` + `smaa_area.bin` (179 200 B) + `smaa_search.bin` (1 024 B, MIT Jimenez et al. 2013) | `CompositorNodeAntiAliasing` (SMAA 1x, `default` / `sharp corners` / `round corners`) & `CompositorNodeZcombine` (`Anti-Alias = True`, avec/sans `Use Alpha`, + `Depth`) | `tests/differential/verify_w271_smaa.py` | `mapping/w271_smaa_parity_report.json` | **6/6 PASS**, err max `2.94e-8` (`tol = 3e-6`) |
| `blender_ops_w271_d.rs` | `CompositorNodeBlankImage`, `CompositorNodeRGB`, `CompositorNodeRelativeToPixel` (`Float`/`Vector`, `X`/`Y`/`Greater`/`Smaller`/`Diagonal`/`PerDimension`), `CompositorNodeLevels` (`Combined`/`Red`/`Green`/`Blue`/`Luminance`), `CompositorNodeCurveRGB` (`Standard` & `FilmLike`), `CompositorNodeHueCorrect` (`CURVE_PRESET_MID8` + wrapping), `CompositorNodeGlare` (les 7 types : `Bloom` H/M/L, `Fog Glow`, `Simple Star` diag/axis, `Streaks`, `Ghosts`, `Sun Beams` `Jitter=0`, `Kernel` Float/Color), `CompositorNodeDBlur`, `CompositorNodeDisplace` (`Nearest`/`Bilinear`), `CompositorNodeCornerPin` (`Nearest`/`Bilinear`, homographie + masque `Plane` SMAA + fallback non-convexe), `CompositorNodeInpaint` (1+JFA + flou gaussien séparable variable) | `tests/differential/verify_w271_d.py` | `mapping/w271_d_parity_report.json` | **34/34 PASS**, err max `1.86e-6` sur 33 cas (`tol = 3e-6`) et `3.70e-6` sur `corner_pin_bilinear_clip_img` (`tol = 5e-6`, voir note ci-dessous) |

## Note honnête OCIO (`ConvertColorSpace` / `ConvertToDisplay`)

- Dans Blender 5.2.2 LTS (`config.ocio:133-146`), le chemin CPU OpenColorIO `ExponentWithLinearTransform` utilise une approximation SSE2 `exp2/log2` de `pow` :
  - `Linear Rec.709 → sRGB` et `ConvertToDisplay(Standard, sRGB, invert=False)` retournent `1.00000668` pour `1.0` (`err max = 6.74e-6 ≤ 1e-5`).
  - `sRGB → Linear Rec.709` et `ConvertToDisplay(Standard, sRGB, invert=True)` retournent `1.00002408` pour `1.0` (`err max = 2.41e-5` vs OCIO CPU).
- L'implémentation Rust `linear_to_srgb` / `srgb_to_linear` implémente exactement IEC 61966-2-1 (`BLI_math_color.cc:481-497`), avec `max_abs_error_vs_iec61966 = 1.43e-7`. Elle n'altère pas la formule standard pour copier le biais polynomial SSE2 d'OCIO.
- Les espaces nommés OCIO non-sRGB (`AgX`, `Filmic`, `ACES2065-1`, looks créatifs) nécessitent les LUTs/config OCIO complètes de Blender.

## Détails techniques notables

- `CompositorNodeBokehImage` (`bokeh_kernel.cc:82,90`) : `offset = float(double(pi)/2.0 - double(ext_angle_f32))` puis `rot = angle - offset` en `f32`. Respecter l'arrondi intermédiaire `f32` sur `offset` ramène l'erreur sur les 262 144 pixels (512×512) de `6.10e-5` à **`0.0` exact**.
- `CompositorNodeBlur` (`Fast Gaussian`) : vérifié sur les 3 branches (`sigma < 3` séparable direct, `3 ≤ sigma < 32` Deriche IIR 4e ordre avec `norm` casté en `f32` comme dans `deriche_gaussian_coefficients.cc:178`, et `sigma ≥ 32` Van Vliet en banque parallèle de deux sections 2e ordre).
- `CompositorNodeConvolve` : la convolution circulaire FFTW zero-padded de Blender (`convolve.cc:154-262`) coïncide à `4.86e-7` max avec notre convolution spatiale directe zero-padded normalisée par la somme en `f64`.
- `CompNodeKind` dans `crates/aether_compositor/src/lib.rs` : 27 bras branchés sur les implémentations Blender exactes (`Posterize`, `Normalize`, `RgbToBw`, `BlankImage`, `BokehImage`, `AntiAliasing`, `Despeckle`, `BilateralBlur`, `BokehBlur`, `Kuwahara`, `Inpaint`, `ChannelMatte`, `ChromaMatte`, `ColorMatte`, `DistanceMatte`, `ColorCorrection`, `ColorSpill`, `ConvertColorSpace`, `Convolve3x3`, `DiffMatte`, `DilateErode`, `LensDistortion`, `LumaMatte`, `MapUv`, `MaskToSdf`, `TranslatePx`, `ZCombine`).
- `CompositorNodeCornerPin` (`corner_pin_bilinear_clip_img`) : l'écart max de `3.70e-6` à `xy = [10, 9]` est amplifié par le fort gradient HDR adjacent `(11, 10) = (3.2, 2.1, 0.9)`. Par rapport à l'homographie analytique exacte en `f64` (`[0.69985532, 0.55606301, 0.52864401, 0.92833731]`), notre calcul `f32` s'écarte de `1.14e-6` (`[0.69985646, ...]`) contre `4.84e-6` pour Blender (`libmv` SVD + `float3x3`, `[0.69986016, ...]`), soit une tolérance justifiée de `5e-6` (`< 1e-5`).
- Sous-modes non portés en `w271_d` (documentés honnêtement) : `CompositorNodeGlare` `Sun Beams` avec `Jitter > 0` (hash aléatoire Blender non porté ; vérifié à `Jitter = 0.0`), et échantillonnage `Bicubic`/`Anisotropic` sur `Displace`/`CornerPin` (`Nearest`/`Bilinear` portés).
- `CompositorNodeGlare` (`Fog Glow`) : la convolution spatiale directe zero-padded utilisant `compute_fog_glow_kernel_value` et la normalisation `f64` sur la grille `next_even_humble` (`blenlib/intern/fftw.cc`) coïncide à `3.59e-7` max avec la FFT circulaire FFTW3 de Blender.
- Helpers internes réutilisés sans duplication (`pub(crate)`) : `blender_ops_w271_a::symmetric_separable_weights`, `blender_ops_w271_c::run_jfa`, `blender_ops_w271_smaa::smaa_float` (SMAA 1x scalaire `threshold=0.1, lca=2.0, corner_rounding=25` pour le masque `Plane` de `CornerPin`).

## Vérification finale

- `cargo check --offline --target-dir target/sub_comp -p aether_compositor --all-targets` → OK, **0 avertissement**.
- `cargo test --offline --target-dir target/sub_comp -p aether_compositor --lib --quiet` → **14 passed; 0 failed**.
- Suites différentielles Blender 5.2.2 LTS (`d13f752e3b9c`) : `verify_w271_a.py` (`18/18`), `verify_w271_b.py` (`19/19` + 2 OCIO SSE2 caractérisés), `verify_w271_c.py` (`19/19`), `verify_w271_smaa.py` (`6/6`), `verify_w271_d.py` (`34/34`) → **96/96 PASS**, code de sortie `0`.

## Inventaire exact des 87 `CompositorNode*` de `nodes/composite/nodes/` (Blender 5.2.2 LTS)

### Couverts — `codex_w2_color.rs` (6)
`CompositorNodeAlphaOver`, `CompositorNodeBrightContrast`, `CompositorNodeExposure`, `CompositorNodeInvert`, `CompositorNodePremulKey`, `CompositorNodeSetAlpha`

### Couverts — Vagues 266–269 (20 + `CompositorNodeGamma` nœud fonction partagé)
`CompositorNodeHueSat`, `CompositorNodeColorBalance`, `CompositorNodePosterize`, `CompositorNodeRGBToBW`, `CompositorNodeFlip`, `CompositorNodeSeparateColor`, `CompositorNodeCombineColor`, `CompositorNodeSwitch`, `CompositorNodePixelate`, `CompositorNodeBoxMask`, `CompositorNodeEllipseMask`, `CompositorNodeSplit`, `CompositorNodeLumaMatte`, `CompositorNodeCrop`, `CompositorNodeColorCorrection`, `CompositorNodeFilter`, `CompositorNodeDespeckle`, `CompositorNodeDilateErode`, `CompositorNodeTranslate`, `CompositorNodeNormal`

### Couverts — Vague 271 (36)
Lots A/B/C/SMAA (25) : `CompositorNodeBlur`, `CompositorNodeConvolve`, `CompositorNodeBilateralblur`, `CompositorNodeMaskToSDF`, `CompositorNodeZcombine`, `CompositorNodeChannelMatte`, `CompositorNodeChromaMatte`, `CompositorNodeColorMatte`, `CompositorNodeColorSpill`, `CompositorNodeDiffMatte`, `CompositorNodeDistanceMatte`, `CompositorNodeNormalize`, `CompositorNodeConvertColorSpace` (subset sRGB/Linear Rec.709), `CompositorNodeConvertToDisplay` (subset Standard/sRGB), `CompositorNodeKuwahara`, `CompositorNodeAntiAliasing`, `CompositorNodeBokehImage`, `CompositorNodeBokehBlur`, `CompositorNodeLensdist` (Radial/Fit/Horizontal ; `Jitter` hash non porté), `CompositorNodeScale` (Relative, Nearest/Bilinear), `CompositorNodeRotate` (Nearest/Bilinear), `CompositorNodeTransform` (Nearest/Bilinear), `CompositorNodeTonemap`, `CompositorNodeMapUV` (Nearest/Bilinear), `CompositorNodeDoubleEdgeMask`.

Lot D (`blender_ops_w271_d.rs`, 11) : `CompositorNodeBlankImage`, `CompositorNodeRGB`, `CompositorNodeRelativeToPixel`, `CompositorNodeLevels`, `CompositorNodeCurveRGB`, `CompositorNodeHueCorrect`, `CompositorNodeGlare` (7 modes ; `Sun Beams` `Jitter=0`), `CompositorNodeDBlur`, `CompositorNodeDisplace` (Nearest/Bilinear), `CompositorNodeCornerPin` (Nearest/Bilinear), `CompositorNodeInpaint`.

**Total couvert : 62 / 87 (+ `CompositorNodeGamma`), soit 100 % des nœuds compositeur portables en standalone sans scène/MovieClip/I/O.**

### Restants — `CONTEXT_REQUIRED` (25 / 87)

**Dépendants de render passes, IDs, Cryptomatte, MovieClip, Sequencer, scène, polices, I/O ou bibliothèques externes (25) :**
- Render passes / IDs / Cryptomatte : `CompositorNodeRLayers`, `CompositorNodeIDMask`, `CompositorNodeCryptomatte`, `CompositorNodeCryptomatteV2`, `CompositorNodeVecBlur`
- MovieClip / Tracking / Stabilization : `CompositorNodeMovieClip`, `CompositorNodeMovieDistortion`, `CompositorNodeTrackPos`, `CompositorNodePlaneTrackDeform`, `CompositorNodeStabilize`
- Sequencer / Scene / View / Mask / UI / I/O / Font : `CompositorNodeSequencerStripInfo`, `CompositorNodeSceneTime`, `CompositorNodeTime`, `CompositorNodeSwitchView`, `CompositorNodeMask`, `CompositorNodeImage`, `CompositorNodeOutputFile`, `CompositorNodeViewer`, `CompositorNodeStringToImage`
- Bibliothèques externes / contexte caméra / multi-opérateurs : `CompositorNodeDenoise` (OpenImageDenoise), `CompositorNodeDefocus` (CoC caméra/Z-buffer), `CompositorNodeKeying` (graphe composite complet), `CompositorNodeKeyingScreen` (markers tracking), `CompositorNodeImageInfo` (métadonnées domaine), `CompositorNodeImageCoordinates` (métadonnées domaine)

*Note : aucun nœud de la liste demandée pour les lots A/B/C/D n'a été supprimé dans Blender 5.2.2 LTS.*
