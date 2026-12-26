# Scène, interface et graphe

## Mesures

Dix objets Mesh sans faces, chacun avec le même nombre de points. Chaque processus construit sa scène avant de lancer les mesures. Le parcours complet évalue chaque objet en coordonnées monde avec un seul worker. Deux clés sont ensuite invalidées, une seule redemandée. Les instantanés Arc sont conservés sans copie des maillages inchangés. Le test vérifie la persistance du point source, le partage du maillage intact et la présence de la seconde invalidation. Le pic mémoire est le maximum du working set Windows du processus (psutil). Les chiffres ci-dessous sont les médianes de trois processus par taille, sauf les pics. Machine sous charge concurrente, pas de mesure avant/après contrôlée.

| Sommets | Complet ms | Ciblé ms | Copie graphe µs | Invalidation µs | Cache chaud ns | Pic octets |
|---:|---:|---:|---:|---:|---:|---:|
| 10 000 | 0,4695 | 0,0414 | 5,2 | 0,9 | 12 | 6 746 112 |
| 100 000 | 3,0817 | 0,2803 | 6,1 | 2,1 | 11 | 16 044 032 |
| 1 000 000 | 23,9206 | 2,7625 | 4,2 | 1,9 | 10 | 108 756 992 |

Le cache chaud mesure un retour sans travail sur le graphe propre, en moyenne sur mille appels par essai. Le différentiel couvre seulement l'origine transformée par (0,5, −1, 2), exactement représentable en f32 et f64. Écart maximal nul, tolérance nulle, même référence Blender pour les neuf exécutions. Aucune conclusion sur les maillages à faces, les modificateurs coûteux ou la latence GPU. Reproduction dans VALIDATION_CODEX_BLOCKERS.md, résultats bruts dans mapping/codex_benchmark_results.json.

## Interfaces

- EvaluationGraph::evaluate_targets sélectionne les ancêtres sales des clés demandées. Le graphe ne copie plus la table complète des valeurs pour préparer ses résultats. La publication reste transactionnelle. Le calcul de topologie mutualise les invalidations. Les niveaux sont encore parcourus lors d'une demande non vide.
- SceneObject::evaluate_world_mesh transforme directement le tampon local possédé avant recalcul des normales. La source est conservée.
- serve_supervision_interactive sert un panneau indépendant de Vulkan. Sélection multiple par Ctrl/Maj, inspecteur, pas de translation, axes glissables (100 px par pas), pile activable, réordonnable et supprimable, image de scène, validation MCP, undo et redo. Le clic Vulkan sélectionne aussi la ligne. Les modifications HTTP utilisent POST avec X-Aether-Edit: 1. Les anciens clients GET de mutation doivent migrer. Le serveur en lecture seule reste distinct.
- Sauvegarde atomique et chargement vérifié de codex_supervision.aether.json à la racine moteur, plafond de lecture 128 Mio. Périmètre Scene uniquement, hors tables autonomes du moteur. L'interface ne lance pas de commande arbitraire. Le contrôle temporel change scene.frame sans simuler la lecture animée. Les axes sont ceux d'un manipulateur 2D et ne sont pas projetés sur le maillage. La console expose validate.scene et les réponses des opérations. Le tableau de bord se recharge après édition. La sélection est locale au panneau et les indices concernent la dernière liste reçue. Pas de test manuel GPU ou de validation navigateur de bout en bout.

## Reprise ultérieure

Le tableau ci-dessus reste la campagne historique de points sans faces. La nouvelle campagne sur surfaces indexées parentées, les identifiants d'objets stables et les contrôles du panneau web sont traités séparément dans [VALIDATION_CODEX_CORE_UI_CONTINUATION.md](VALIDATION_CODEX_CORE_UI_CONTINUATION.md). Le nouveau rapport distingue explicitement les cas exécutés de ceux encore non vérifiés.
