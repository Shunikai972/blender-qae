# Validation Wave 151 — `102` opérateurs headless supplémentaires (`extensions.*`, `preferences.*`, `file.*`, `text.*`, `asset.*`, `info.*`, `screen.*`, `ui.*`)

- **Référence Blender** : `Blender 5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Date** : 2026-12-24
- **Périmètre** : `102` opérateurs réels en pur Rust (`#![forbid(unsafe_code)]`) dans [ops_wave151.rs](file:///<AETHER_ROOT>/crates/aether_mcp/src/ops_wave151.rs), [ops_wave151_prefs_ext.rs](file:///<AETHER_ROOT>/crates/aether_mcp/src/ops_wave151_prefs_ext.rs), [ops_wave151_file_ui.rs](file:///<AETHER_ROOT>/crates/aether_mcp/src/ops_wave151_file_ui.rs), réutilisant le vrai `TextBuffers` d'[ops_wave82.rs](file:///<AETHER_ROOT>/crates/aether_mcp/src/ops_wave82.rs) (sans duplication, avec confinement strict dans `repo_root` bloquant chemins absolus et traversées `..`) :
  - `extensions.*` (`23`) : registre local de paquets, marquage/obsolescence/désinstallation, verrouillage/rafraîchissement local de dépôts, drapeau `allow_online` sans accès réseau sortant réel, tags, thèmes.
  - `preferences.*` (`24`) : add-ons, chemins `autoexec`, dépôts, keyconfigs (détection de conflits + export/import JSON confiné), studio lights, filtres, thème par défaut.
  - `file.*` (`19`) : navigation réelle confinée (`edit_directory_path`, `parent`, `previous`, `next`, `refresh`, `hidedot`, `start_filter`), `directory_new` réel, sélection, tri, numérotation.
  - `text.*` (`10`) : `open`, `reload`, `save`, `save_as`, `resolve_conflict` confinés, `scroll`, `start_find`, `autocomplete`, `indent_or_autocomplete`, `update_shader`.
  - `asset.catalogs_save` (`1`), `info.select_pick` (`1`), `screen.*` (`3` : `area_options`, `drivers_editor_show`, `region_scale`), `ui.*` (`21` : valeurs par défaut, propriétés, presse-papiers interne, filtres, overrides, items de vue).
- **Non routés volontairement (`68`)** : téléchargements réseau / marketplace, installations binaires OS, associations de fichiers Windows, eyedroppers et glisser-déposer modaux.
- **Audit opérateurs (`tools/audit_operators.py`)** : `routed = 2 431 / 2 499` (`97,3 %`), `described_native = 1 951` (`78,1 %`), `fully_routed_modules = 65 / 77`, `missing = 68`, `refused = 480`, `unverified = 0`.
- **Tests Cargo** : `aether_mcp --lib` **`20/20 PASS`** (`0` avertissement).
