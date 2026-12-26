# Validation — Vague 277 (`A2` — `aether_core`, `aether_scene`, `aether_rna`, `aether_depsgraph`)

- Date : 2026-12-25
- Référence : Blender 5.2.2 LTS (`v5.2.2`, hash `d13f752e3b9c`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- Mode : pur Rust (`#![forbid(unsafe_code)]`), 0 dépendance ajoutée, 0 avertissement.

## Vérifications exécutées
- `cargo test --offline --target-dir target/sub_io_rig --lib -p aether_core -p aether_scene -p aether_rna -p aether_depsgraph --quiet` : **EXIT 0** — **25/25 PASS** (`aether_core 8/8`, `aether_scene 6/6`, `aether_rna 7/7`, `aether_depsgraph 4/4`).
- `python tests/differential/verify_w277_core.py` (`mapping/w277_core_parity_report.json`) : **EXIT 0** — **27/27 PASS, 0 FAIL, `max_abs_error = 3.794e-07`**.
  - Note : `rna.guard.reject_readonly` utilisait initialement `obj.matrix_world` (qui est writable en Python Blender car décomposé en TRS) ; corrigé pour tester la propriété réellement en lecture seule `obj.type`.
