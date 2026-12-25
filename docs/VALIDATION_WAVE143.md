# Validation Wave 143 — Opérateurs headless `grease_pencil.*`, `sequencer.*`, `object.*`, `paint.*`, `particle.*`, `mask.*`, `scene.*`

- **Référence Blender** : `Blender 5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Date** : 2026-12-24
- **Périmètre** : `180` opérateurs réels en pur Rust (`#![forbid(unsafe_code)]`) dans `ops_wave143.rs`, `ops_wave143_gp.rs` et `ops_wave143_seq.rs` (`84 grease_pencil.*`, `44 sequencer.*`, `23 object.*`, `9 paint.*`, `11 particle.*`, `8 mask.*`, `1 scene.*`). Les opérations modales/GUI/lasso/brosse interactive restent explicitement refusées.
- **Audit opérateurs (`tools/audit_operators.py`)** : `described_native = 1512 / 2499`, `refused = 705`, `missing = 282`, `unverified = 0`.
- **Correctif d'algorithme** : conversion de l'angle intérieur Blender de `object.lineart_bake_strokes` (`PI - crease_threshold`, `140° → 40°` entre normales) pour correspondre à `apply_lineart_silhouette_edges`.
- **Résultats différentiels** (`mapping/wave143_parity_report.json`) : **4/4 PASS**
  - `gp_layers_and_simplify_fixed_step1` : erreur max `0.0` (`layers=2`, `pts=3`, couleur inversée `[0.75, 0.5, 0.25, 1.0]`)
  - `sequencer_strip_range_and_modifier` : exact (`[5, 25]`, `["COLOR_BALANCE"]`, texte `"AETHER"`)
  - `object_lineart_cube_all_creases` : exact (`12 == 12` arêtes)
  - `paint_vert_select_linked_cube` : exact (`8 == 8` sommets)
- **Tests Cargo** : `aether_mcp` lib `14/14` (0 avertissement).
