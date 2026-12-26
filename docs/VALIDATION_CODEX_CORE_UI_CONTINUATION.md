# AETHER : reprise du bloc D

## Ce qui a changé

Le sélecteur échange désormais des identifiants texte `obj:<u64>`, au lieu des numéros de ligne. Une commande partie d’un onglet périmé est refusée, et la vue se recharge sans appliquer ni rejouer l’édition. Les commandes groupées sont transactionnelles. Le serveur historique reste disponible pour ses anciens clients.

Les chemins d’évaluation monde parentés et contraints transforment le tampon local déjà possédé et recalculent les normales. La copie supplémentaire de tout le maillage dans ces deux chemins a été supprimée, sans modifier la source. Aucun gain relatif de temps n’est affirmé sans un avant/après contrôlé.

## Vérifications

- Serveur HTTP et interface : **PASS**, 47 contrôles réussis ; voir le rapport pour les contrôles effectivement exécutés.
- Suite Cargo des sept crates : **PASS**. Recontrôle ciblé du round-trip et de la sélection stable dans le binaire Rust : **PASS**.
- Surfaces Rust vs Blender : **PASS**. Les trois oracles Blender couvrent les coordonnées et normales de dix objets aux deux poses. Seules les comparaisons terminées figurent ci-dessous.

| Sommets | Triangles par pose | Sommets comparés | Normales comparées | Max XYZ | Max normale | Monde ms (poses 1 / 2) | Pic processus (Mio) |
|---:|---:|---:|---:|---:|---:|---:|---:|
| 10000 | 17820 | 20000 | 35640 | 0 | 6.02e-08 | 2.50 / 2.66 | 8.8 |
| 100000 | 196020 | 200000 | 392040 | 0 | 6.02e-08 | 25.55 / 23.38 | 32.2 |
| 1000000 | 1978020 | 2000000 | 3956040 | 0 | 6.02e-08 | 222.31 / 226.03 | 267.2 |

Cargo : 52 réussis, 0 échoués, 0 ignorés et 0 avertissements. aether_cinematics: 1, aether_core: 8, aether_depsgraph: 7, aether_rna: 7, aether_scene: 21, aether_semantics: 2, aether_ui: 6. Les deux contrôles UI relancés séparément sont compris dans ces 52.

**Régression reproduite dans Edge.** Avant correction, l’appui atteignait réellement la ligne X à (559,384), pas de 0,5 m valide. À +50 pixels, le mouvement et le relâchement étaient reçus par le texte voisin ; l’ancien gestionnaire attaché uniquement à la ligne n’appliquait rien. Le suivi du geste mémorise désormais la sélection et l’identifiant du pointeur à l’appui, observe mouvement et relâchement sur la fenêtre et annule au blur/pointercancel. Le geste du banc reste inchangé. Trace avant correction : `mapping/codex_editor_gizmo_regression_before.json`.

Positions binaires dyadiques : tolérance 0 ; normales f32 vs f64 : 1e-6 par composante. Temps de la seule évaluation, sans écritures disque. Pic du processus Rust, pas de l’ensemble du poste. Les mesures historiques sans faces (graphe sale, cache chaud et COW) restent dans le rapport d’origine.

- Environnement : formats Blender + FFmpeg confirmés : {'AVIF': 'PASS', 'JPEG2000': 'PASS', 'WEBP': 'PASS'}. OIDN CPU : PASS. ShaderNodeScript OSL CPU : PASS. Générateur MSVC : BLOCKED. Les preuves, commandes et limites détaillées figurent dans `VALIDATION_CODEX_BLOCKERS.md`.

## Contrat pour les intégrations

Lire `GET /api/editor` et conserver les chaînes `view_token` et `objects[].id` sans les convertir en nombres JavaScript. Pour une translation, envoyer `POST /api/edit/at/<view_token>/x/<idA>,<idB>/0.5` avec l’en-tête `X-Aether-Edit: 1`. Une réponse JSON `ok: false, stale: true` impose de relire la scène et de faire confirmer une nouvelle sélection ; ne pas rejouer automatiquement. Les sauvegardes et validations seules n’invalident pas le jeton. L’ordre visuel n’est pas un identifiant.

## Reproduire

```powershell
cargo build --offline --locked --target-dir target/codex_core_ui -p aether_ui --example codex_editor_http -j1
python tests/differential/verify_codex_core_ui_http.py --browser
cargo build --offline --locked --release --target-dir target/codex_core_ui -p aether_scene --example codex_surface_benchmark -j1
python tests/differential/verify_codex_surface_benchmark.py
```

Utilisation normale : `aether_cli supervise 127.0.0.1:8788`, puis ouvrir l’adresse affichée. Les sauvegardes se font dans le dossier courant. Le test ouvre un dossier jetable et n’écrit pas dans la scène de l’utilisateur. Pour un binaire CLI compilé séparément, le même test accepte `--cli-exe CHEMIN_AETHER_CLI --browser`.

En présence d’un Cargo antérieur actif sur la cible D : les compilations secondaires utilisent exclusivement ses dépendances et un sous-dossier privé, sous un verrou de coordination entre blocs. Les lignes `--isolated-rustc` et les empreintes des dépendances se trouvent dans les manifestes de compilation. Cette voie ne vaut pas un test vert de tout le workspace.

## Limites

- Le test HTTP emploie le même serveur que la CLI sur une scène jetable. Ni le picking ni le rendu Vulkan ne sont validés ; le chemin GPU actuel évalue chaque objet seul, distinct du chemin hiérarchique CPU mesuré. Aucune parité générale de l’interface et aucun backend Rust autonome OSL/OIDN/AVIF/JP2/WebP.
- Le différentiel CPU porte sur des surfaces triangulées en relief parentées, des translations et des échelles positives dyadiques. Aucun déformeur ni rotation dans cette nouvelle série ; aucun gain avant/après chiffré.
- La sauvegarde couvre Scene, pas toutes les tables du moteur. Les anciens clients HTTP basés sur des indices restent compatibles. Le jeton décrit l’état pendant une session serveur. Une sélection ambiguë par nom n’est pas appliquée au mauvais objet. La timeline change une image ; pas de simulation de lecture.

Inventaire et empreintes des sources : `mapping/codex_core_ui_continuation.json`.

### Recontrôle des points et du graphe

Neuf exécutions du binaire release préexistant (trois par taille), nouvelle référence Blender indépendante sur le point sonde, erreur maximale : 0.0. À un million de points : évaluation complète médiane 24.2191 ms, évaluation ciblée 2.4600 ms, retour cache chaud moyen par itération (médiane des essais) 9 ns, instantané Arc 3.6 µs, pic 108761088 octets. Pas une comparaison de vitesse entre versions. Données : `mapping/codex_point_benchmark_continuation.json`.

### Preuve finale de l’interface

**47/47** : 30 assertions sur le serveur HTTP, 17 contrôles navigateur et capture. Rebuild ciblé final : sortie 0, 0 avertissement. Même glissement de 50 px, même relâchement sur le texte : +0,25 m sur l’objet choisi, voisin inchangé. Pile, timeline, sauvegarde/rechargement et console vérifiées dans Edge. Capture de la vraie interface : `mapping/codex_editor_http_browser.png` (1217 × 767). Ce n’est pas un rendu GPU Vulkan.

Suite finale après correction HTML : PASS, 52 tests réussis, 0 échoués, 0 ignorés, 0 avertissements, sortie Cargo 0. Journal : `target\codex_core_ui\codex_secondary_d\ui\codex_final_seven_crates.log`.

### Inventaire exact du lot D

**Modifiés**
- `crates/aether_ui/src/codex_editor.html`
- `crates/aether_ui/src/codex_editor.rs`
- `crates/aether_ui/src/lib.rs`
- `crates/aether_scene/src/lib.rs`
- `crates/aether_scene/src/datablocks.rs`
- `crates/aether_scene/src/object_constraints.rs`
- `docs/VALIDATION_CODEX_BLOCKERS.md`
- `docs/VALIDATION_CODEX_CORE_UI.md`
- `mapping/codex_benchmark_results.json`
- `tests/differential/verify_codex_core_ui.py`

**Sources et scripts créés**
- `crates/aether_ui/examples/codex_editor_http.rs`
- `crates/aether_scene/examples/codex_surface_benchmark.rs`
- `tests/differential/verify_codex_core_ui_http.py`
- `tests/differential/verify_codex_surface_benchmark.py`
- `tests/differential/verify_codex_runtime_codecs.py`
- `tests/differential/verify_codex_runtime_oidn.py`
- `tests/differential/verify_codex_runtime_osl.py`
- `tests/differential/verify_codex_windows_cpp.py`
- `tests/differential/codex_core_ui_isolated_rustc.py`
- `tests/differential/codex_core_ui_summary.py`

**Documents, rapports et capture créés**
- `docs/VALIDATION_CODEX_CORE_UI_CONTINUATION.md`
- `mapping/codex_core_ui_continuation.json`
- `mapping/codex_surface_reference.json`
- `mapping/codex_point_benchmark_continuation.json`
- `mapping/codex_point_environment_continuation.json`
- `mapping/codex_surface_benchmark_parity_report.json`
- `mapping/codex_runtime_codecs_native_report.json`
- `mapping/codex_runtime_codecs_parity_report.json`
- `mapping/codex_runtime_osl_parity_report.json`
- `mapping/codex_runtime_oidn_parity_report.json`
- `mapping/codex_msvc_toolchain_probe.json`
- `mapping/codex_core_ui_http_parity_report.json`
- `mapping/codex_editor_http_browser.png`
- `mapping/codex_editor_gizmo_regression_before.json`
- `mapping/codex_core_ui_uiunit_results.json`
- `mapping/codex_core_ui_unit_results.json`

Sauvegardes : `tests/codex_backup_core_ui_20261225_2349` et `tests/codex_backup_core_ui_gizmo_20261226`. Sources de référence et zones Gemini non modifiées par ce bloc.
