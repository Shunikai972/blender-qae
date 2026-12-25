# AETHER · Validation de la vague 139

## `+180` opérateurs headless réels (`armature.*`, `pose.*`, `curve.*`, `curves.*`, `brush.*`, `ed.*`, `sculpt.*`, `action.*`, `font.*`)

- **Code** : `crates/aether_mcp/src/ops_wave139.rs`, `crates/aether_mcp/src/ops_wave139_rig_curve.rs`, `crates/aether_mcp/examples/wave139_ops.rs`, `tests/differential/verify_wave139.py`.
- **Correctif d'intégrité** : `armature.autoside_names` remappe désormais `selected_bones`, `hidden_bones` et `pose` après renommage `.L`/`.R` (`verify_wave139.py` mis à jour vers l'API Blender 5.2 `pb.select`).
- **Résultats différentiels (`mapping/wave139_parity_report.json` — `3/3 PASS`)** :
  - `armature_autoside_names_xaxis_vs_blender` : `["Arm.L", "Leg.R"] == ["Arm.L", "Leg.R"]`
  - `pose_rotation_mode_set_quaternion` : `{"Arm.L": "QUATERNION", "Leg.R": "QUATERNION"}` exact vs Blender 5.2.2 LTS
  - `action_font_brush_curves_state` : `preview_range=[10, 120]`, `font_text="AETHER"`, `brush_size=45.0`, `cyclic=true`
