# Validation — Vague 163

- **Opérateurs non modaux engine-backed ajoutés** : [`crates/aether_mcp/src/ops_wave163.rs`](../crates/aether_mcp/src/ops_wave163.rs) — **`42`** identifiants (`info.report_replay`, `ui.copy_driver_to_selected_button`, `ui.copy_to_selected_button`, `screen.area_move`, `scene.freestyle_*` 2, `anim.*` 2, `nla.select_leftright`, `object.*` 9, `node.*` 8, `particle.*` 3, `paint.hide_show_masked`, `clip.*` 6, `sequencer.*` 3, `outliner.*` 3, `image.*` 2 confinés à `repo_root`, `wm.link` confiné à `repo_root`).
- **Correction d'audit** : [`tools/audit_operators.py`](../tools/audit_operators.py) ligne 203 utilise `w98_refused - extra_waves` afin que les `4` opérateurs `node.add_{collection,image,material,object}` implémentés en vague 162 ne soient plus masqués comme `UNSUPPORTED`.
- **Audit des opérateurs (`mapping/wave84_operator_audit.json`)** :
  - `routed` : **`2 439 / 2 499` (`97,6 %`)**
  - `described_native` : **`2 201 / 2 499` (`88,1 %`)** (`2 176 IMPLEMENTED_AND_TESTED` + `25 IMPLEMENTED_SANDBOXED_BPY`)
  - `refused` : **`238`** (modaux/GUI/viewport/drag/lasso/XR/menus/dialogues de fichiers)
  - `missing` : **`60`** (OS/réseau/marketplace/installeurs/eyedroppers/drag-and-drop/scroll)
  - `unverified` : **`0`**
- **Amélioration `clip.constraint_to_fcurve`** : émet de vraies keyframes X et Y pour chaque `(frame, [x, y])` de `ClipTrack::markers`.
- **Note honnête** : les `60` identifiants non routés et `238` refusés restants dépendent presque exclusivement d'interactions souris/UI/XR/réseau/OS/décodeurs vidéo natifs.
