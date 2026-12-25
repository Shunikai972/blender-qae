# Audit des fonctionnalités applicatives de la vague 81

> État historique. La [vague 83](VALIDATION_WAVE83.md) vérifie une frappe Inflate symétrique et teste le calcul Vulkan.

Référence Blender 5.2.2 LTS, d13f752e3b9c. Le script `tests/differential/verify_wave81.py` exécute l’exemple Rust et les opérations Blender en processus distincts. Les mesures figurent dans `mapping/wave81_parity_report.json`.

| Fonctionnalité | Statut | Preuve et portée |
|---|---|---|
| core.depsgraph_incremental | PARITY_VERIFIED | Les trois modifications (parent, enfant, objet indépendant) donnent les mêmes ensembles de transformations invalidées et positions monde. Blender expose les mises à jour, pas l’ordre interne. L’ordre topologique est testé côté Rust. |
| sculpt.brushes_symmetry | TESTED | Le déplacement Grab symétrique en Z avec décroissance linéaire concorde sur sept sommets avec l’édition proportionnelle à deux centres. Ce contrôle indirect ne valide pas une frappe du moteur Sculpt. |
| core.persistent_ids | TESTED | Les identifiants de session Blender ne couvrent pas les révisions et la provenance AETHER. |
| geometry.ir | TESTED | Grammaire et vérification de types propres à AETHER. |
| semantics.scene_graph | TESTED | Provenance, confiance et relations spécifiques au moteur. |
| scene.transactions_undo | TESTED | Le système d’annulation Blender ne fournit pas les transactions, aperçus et différences JSON AETHER. |
| mcp.server_stdio_http | TESTED | Protocole et transports du serveur local. |
| audio.pcm_wav_lipsync | TESTED | Le seul chargement WAV ne validerait pas la courbe RMS par image. Aucun équivalent direct de cette enveloppe n’a été vérifié. |
| compat.bpy_safe_parser | TESTED | Le sous-ensemble déclaratif AETHER a ses propres règles de refus. |
| ui.ai_supervision_panel | TESTED | Tableau de bord web et API locaux. |
| io.fbx_ascii_export | TESTED | L’importeur fourni refuse le FBX ASCII dans scripts/addons_core/io_scene_fbx/import_fbx.py, ligne 3093. |

Les 32 entrées subsystem.* déjà TESTED conservent leur statut. Les blocages GPU et CMake restent distincts.
