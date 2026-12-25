# Validation Wave 147 — Les 25 opérateurs `console.*`, `script.*` et `text.run_script` en pur Rust sandboxé

- **Référence Blender** : `Blender 5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Date** : 2026-12-24
- **Périmètre** : `25` opérateurs (`21 console.*`, `3 script.*`, `1 text.run_script`) implémentés dans [ops_wave147.rs](file:///<AETHER_ROOT>/crates/aether_mcp/src/ops_wave147.rs) suite à la demande explicite de l'utilisateur.
  - Exécution strictement restreinte au parseur sûr pur Rust `aether_python::parse_safe_bpy_script` (zéro shell/OS arbitraire) : `import os`, `eval(`, `exec(`, `open(`, `__import__`, `subprocess`, `socket`, et toute traversée de chemin hors `repo_root` sont refusés.
  - `console.*` gère un vrai REPL à état complet (`input`, `cursor`, `selection`, `history`, `scrollback`, `clipboard`, `autocomplete` branché sur `operators_cache`).
  - `script.reload` recharge réellement `mapping/operators.json`.
- **Tests Cargo** : `aether_mcp` **`26/26 PASS`** (dont `wave147_console_and_safe_bpy_scripts_work_and_block_os`, `wave83_routes`, `ops_wave82`), `0` avertissement.
