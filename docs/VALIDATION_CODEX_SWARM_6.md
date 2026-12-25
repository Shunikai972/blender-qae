# AETHER — Validation Codex Swarm 6

**Checkpoint de travail, non final.** Six agents réellement lancés, GPT-6.2 Astra Ultra. Référence Blender 5.2.2 LTS d13f752e3b9c4f8c261cda552b1021f8bcc0382c.

Le premier build global a rencontré une édition intermédiaire concurrente de vdb_dense.rs (Cargo 101) ; la syntaxe a été corrigée par le propriétaire du fichier. Ne pas présenter ce run comme une validation de non-régression.

Les six périmètres et les interfaces communes ont été séparés. Les tests définitifs et rapports d’agents sont attendus. Le script `tests/differential/verify_codex_swarm_6.py` exécute la sélection Cargo et les neuf bancs sans calculer un pourcentage global fictif.

Le dépôt GitHub indiqué par le propriétaire est public et vide ; publication de sources revues uniquement, pas de répertoire upstream ou target.

## État intermédiaire (01:08 UTC)

- Quad : 20 tests Rust au premier passage ; corrections et relink non validés.
- Champs/zones : 518 cas de référence Blender, comparaison Rust à venir.
- Geometry Nodes : 22/22 premières comparaisons ; 60 graphes oracle au total, nouveaux cas à comparer.
- Alembic/VDB : 77/77 EXACT_MATCH au premier passage ; 5 tests Rust supplémentaires. Seconde série à compiler.
- FBX/USD : 51/59 comparaisons, huit divergences conservées (couleur, bind, normales, héritage échelle).
- Opérateurs : `cargo check` réussi ; 42 références Blender, tests Rust et échanges MCP à vérifier.
- Anciens bancs IO : 21 cas réussis ; quad : 3 cas réussis ; nodes : échec SampleNearestSurface ancien, correctif présent, à rejouer.
- Publication : dépôt public vide, copie de publication séparée préparée, audit initial du périmètre des sources réussi ; aucun push pour le moment.

## État intermédiaire à 01:19 UTC

- Champs/zones : 516/518 ; 10/10 tests Rust ; deux écarts et quatre nouveaux cas à vérifier.
- Geometry Nodes : premier rapport complet 22/25 (3 échecs tilt), R2 62/65. Les 3 tilt sont corrigés ; deux NURBS cycliques et un booléen concave restent divergents.
- Opérateurs : R1 42/42 EXACT_MATCH et 10/10 tests Rust, 6 échanges stdio ; neuf opérateurs. Inventaire 2499 IDs, 2201 déclarés natifs, 238 refus, 60 découverts. R2 corrige le faux succès brush.asset_revert, nouvelle classification statique 2200/239/60 ; vérification runtime R2 pas encore faite.
- Le pilote final inclut maintenant audit en plus du différentiel opérateurs ; statut exact/numérique/partiel distinct.

## État intermédiaire à 01:31 UTC

- Alembic/OpenVDB : 98 assertions exactes (74 Blender/OpenVDB, 11 SDK officiel Alembic, 13 Rust), 50 historiques + 5 nouveaux tests Rust réussis, aucun ignoré ; ne pas sommer au premier lot de 77.
- FBX/USD : 77/77 mesures (41 exactes, 36 numériques), 5 tests Rust ; max 1,41019e-5, sous le seuil 3e-5 ; les 8 rouges R1 sont corrigés.
- Quad R3 : 22 tests Rust, 6 QUALITY_COMPARISON, 6 PARTIAL, 0 FAILED. Suzanne 1734→712 faces (cible 450), normales inversées 32→0, distance 0,253→0,0283 mais aspect P95 6,46→9,95. XYZ 600→248 (cible 255) et aspect 14,4→6,01 mais distance 0,1287→0,1369. Compromis retenu, pas de claim QuadriFlow exact.
- Champs/zones et Geometry Nodes : dernier relink en attente du jeton A1. Les opérateurs R2 doivent être rejoués dans la passe globale.

## Gel des six lots (01:34 UTC)

- Champs/zones : 522/522 (485 exacts, 37 numériques), 12 tests Rust, max abs 9,5367431640625e-7.
- Geometry Nodes : 65/65 (27 exacts, 30 numériques, 8 comparaisons de qualité), 6 tests Rust. Les 3 divergences R2 sont corrigées ; NURBS cycliques erreur 0, booléen concave Euler 2/2 et arêtes ouvertes 0/0. Inventaire de classes : 13 partielles, 77 non testées.
- Les six lots sont distincts et les preuves individuelles sont conservées sous `mapping/codex_swarm6_agent_evidence` et `mapping/codex_operator_r1_evidence`. Ne pas compter deux fois les mêmes cas lors de la revalidation.
- Revalidation globale des cinq crates et neuf bancs, avec audit opérateurs R2, lancée. Les rapports individuels sont des preuves locales et non une parité complète du projet.
