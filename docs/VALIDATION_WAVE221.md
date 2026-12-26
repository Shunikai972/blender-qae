# Validation Wave 221 — Transformations & matériaux PBR par objet en place (`viewport.rs`)

- **Architecture** : [viewport.rs](../crates/aether_render/src/gpu/viewport.rs) (`#![forbid(unsafe_code)]`, 100 % rétrocompatible) :
  - Texture `xform_tex` (`4×256 Rgba32Float`, `16 Ko` VRAM, initialisée à l'identité) liée sur `@binding(7)` dans `SHADER` et `@group(0) @binding(0)` dans `SHADOW_SHADER`.
  - Normales transformées par matrice des cofacteurs (inverse-transposée exacte de la sous-matrice `3×3`, supportant les échelles non uniformes).
  - API : `update_object_transform(id, mat4)`, `update_object_transform_trs(id, t, rot_xyz, s)` (**`64 o` `write_texture`, zéro ré-upload vertex buffers, zéro reconstruction bind group**), `reset_object_transforms()`, et `update_object_material(id, mat)` (**`32 o` `write_texture` en place**).
  - Refus explicites : `object_id >= 256` et valeurs non finies (`NaN`/`Inf`).
- **Vérification** :
  - `cargo test -p aether_render --all-features --lib wave221_live_object_transform_zero_reupload -- --nocapture` : **`PASS` (`0,37 s`)**, picking mis à jour après translation/swap/scale, matériau rouge en place, **`11,31 ms` (`88,5 FPS`)** en glisser interactif 10 frames (écriture `64 o` + ombre + MRT + SSGI + SSR + overlay + reset historique).
  - `cargo test -p aether_render --all-features --lib --quiet` : **`34/34 PASS` (`8,11 s`, `0` avertissement)**.
  - `cargo build --quiet -p aether_cli --features vulkan --bin aether` + `python tests/verify_viewport.py` : **`EXIT 0`**.
- **Recomptage disque exact post-W221** : **`117` rapports non-Codex, `644/644 PASS`, `0` échec**.
