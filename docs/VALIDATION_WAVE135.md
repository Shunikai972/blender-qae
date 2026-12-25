# AETHER · Validation de la vague 135

## Fondations sous-systèmes contre les fichiers de production Blender 5.2.2 LTS

- **Référence Blender** : Blender `5.2.2 LTS`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c` (hash `d13f752e3b9c`).
- **Tests Cargo** : `cargo test -p aether_core -p aether_dna -p aether_scene -p aether_compositor -p aether_ui --quiet` → **`26/26 PASS`**.
- **Suite différentielle** : `python tests/differential/verify_wave135.py` → **`3/3 PASS`**.
- **Rapport JSON** : [mapping/wave135_parity_report.json](../mapping/wave135_parity_report.json).

## Modules ajoutés / consolidés

- `crates/aether_core/src/mo_catalog.rs` : parseur GNU Gettext `.mo` (`0x950412de` / `0xde120495`) vérifié sur le vrai `blender.mo` français de Blender 5.2.2 LTS (**`39 341`** messages, `Mesh→Maillage`, `Render→Rendu`, `Scene→Scène`, `Save→Enregistrer` identiques à `gettext.GNUTranslations`).
- `crates/aether_core/src/ocio_lut.rs` : parseur et interpolateur trilinéaire `.cube` 3D LUT vérifié sur `filmic_desat_33.cube` (`33³`, `mid_err = 0.0`, `hi_err = 6.00e-8`).
- `crates/aether_dna/src/blend_thumb.rs` : encodeur/décodeur du bloc `TEST` miniature RGBA8 (`width/height/RGBA8`).
- `crates/aether_scene/src/asset_catalog.rs` : parseur/sérialiseur `blender_assets.cats.txt` (`VERSION 1`, recherche hiérarchique par préfixe).
- `crates/aether_ui/src/font_metrics.rs` : parseur SFNT (`head`/`hhea`/`hmtx`) et mise en page `wrap_lines`.
- `crates/aether_compositor/src/shader_fx.rs` : restauration complète `ShaderFxKind` (`Blur`, `Colorize`, `Pixelate`, `Rim`, `Shadow`, `Glow`, `WaveDistort`) et `apply_shader_fx_stack`.
