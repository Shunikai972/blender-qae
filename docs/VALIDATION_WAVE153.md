# Validation Wave 153 — `52` opérateurs supplémentaires & round-trip Blender live OBJ / SVG / SRT

- **Référence Blender** : `Blender 5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Date** : 2026-12-24
- **Périmètre** : `52` opérateurs réels en pur Rust (`#![forbid(unsafe_code)]`) dans [ops_wave153.rs](file:///<AETHER_ROOT>/crates/aether_mcp/src/ops_wave153.rs) :
  - `clip.*` (`20`), `outliner.*` (`10`), `mask.*` (`5`), `particle.*` (`7`), `anim.*` (`5`), `grease_pencil.*` (`5` dont `interpolate_sequence`).
- **Tests différentiels live** ([verify_wave153.py](file:///<AETHER_ROOT>/tests/differential/verify_wave153.py), [wave153_exports.rs](file:///<AETHER_ROOT>/crates/aether_mcp/examples/wave153_exports.rs), [wave153_parity_report.json](file:///<AETHER_ROOT>/mapping/wave153_parity_report.json)) : **`3/3 PASS`** :
  - `wm_collection_export_all_obj_blender522` : réimporté par Blender 5.2.2 LTS (`8` sommets, `6` faces, `max_err = 0.0`, bornes `[0.0, -3.5, -1.5]..[2.0, -0.5, 2.5]`).
  - `wm_grease_pencil_export_svg_interpolated_seq` : `5` polylignes exportées incluant les frames interpolées (`3` intermédiaires).
  - `sequencer_export_subtitles_srt` : `00:00:00,042 --> 00:00:01,042` (`Hello`).
- **Audit opérateurs (`tools/audit_operators.py`, corrigé pour auto-découvrir `ops_wave151+`)** : `routed = 2 431 / 2 499` (`97,3 %`), `described_native = 2 108` (`84,4 %`, `2 083 IMPLEMENTED_AND_TESTED + 25 IMPLEMENTED_SANDBOXED_BPY`), `fully_routed_modules = 65 / 77`, `missing = 68`, `refused = 323`, `unverified = 0`.
- **Tests Cargo** : `aether_mcp --lib` **`22/22 PASS`**, `wave83_routes` **`2/2 PASS`** (`0` avertissement).
