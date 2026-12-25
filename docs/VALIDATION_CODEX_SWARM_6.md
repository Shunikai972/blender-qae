# Validation intégrée AETHER — Codex Swarm 6

**Résultat final du lot** (UTC 2026-12-25T01:48:55.813920+00:00) : `SUITE_COMMANDS_OK_WITH_RECORDED_LIMITS`. Six sous-agents réellement lancés, `gpt-6.2-astra` avec effort `ultra` ; coordinateur intégration séparé. Référence Blender 5.2.2 LTS, source verrouillée `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`. Aucun pourcentage de parité globale n’est revendiqué.

## 1. Tests intégrés

**Cargo** : 181 réussis, 0 échec, 0 ignoré, 27 blocs y compris les blocs vides, code 0 ; 362,203 s sous charge. Les tests de chaque agent sont inclus et ne sont pas ajoutés une deuxième fois.

| Banc | Code | Cas | Statuts distincts | Temps mural s (incl. compilation/sonde) |
|---|---:|---:|---|---:|
| codex_nodes | 0 | 20 | PASS_UNCLASSIFIED=20 | 73.734 |
| codex_io | 0 | 21 | PASS_UNCLASSIFIED=21 | 19.453 |
| codex_quad_remesh | 0 | 3 | PASS_UNCLASSIFIED=3 | 10.141 |
| codex_quad_advanced | 0 | 12 | QUALITY_COMPARISON=6, PARTIAL=6 | 7.547 |
| codex_fields_zones | 0 | 522 | EXACT_MATCH=485, NUMERICAL_MATCH=37 | 96.719 |
| codex_geometry_nodes | 0 | 65 | EXACT_MATCH=27, NUMERICAL_MATCH=30, QUALITY_COMPARISON=8 | 81.781 |
| codex_alembic_vdb | 0 | 98 | EXACT_MATCH=98 | 54.797 |
| codex_fbx_usd_advanced | 0 | 77 | EXACT_MATCH=41, NUMERICAL_MATCH=36 | 28.407 |
| codex_operators | 0 | 42 | EXACT_MATCH=42 | 90.828 |

Tous les rapports sont frais (neuf commandes), l’audit opérateurs R2 est code 0, refus `brush.asset_revert` réellement testé. Les historiques sont des non-régressions distinctes, pas de cumul avec les cas déjà validés. `QUALITY_COMPARISON` et `PARTIAL` ne sont pas des égalités numériques.

## 2. Périmètres, algorithmes et corrections

- **A1 Quad Remesh** : QEM Garland–Heckbert, champ 4-RoSy, coupes XYZ et soudure d’identité, appariement de triangles, plaques locales, allocation de bandes, reprojection BVH, transfert UV/poids/shape keys. R3 22 tests dédiés/historiques, 12 fixtures : six QUALITY_COMPARISON et six PARTIAL. Suzanne 1734→712 faces pour 450, normales opposées 32→0, distance 0,253→0,0283, aspect P95 6,46→9,95. XYZ 600→248 pour 255, aspect P95 14,4→6,01, distance 0,1287→0,1369 ; symétrie exacte. R3 compromis retenu, pas de QuadriFlow exact.
- **A2 Fields / zones** : contexte/domaines typés, adaptation booléenne par incidence, calcul f32 ordonné, capture opaque, état simultané/nesting/replay/invalidation, foreach borné, échantillonnage sur quad. 480/518→516/518 après correction de câblage Blender à binaire inchangé, puis 522/522 après deux corrections natives et quatre nouveaux cas ; 485 exacts, 37 numériques ; max abs 9,5367431640625e-7, relatif 1,33363612e-5. 12 tests ciblés.
- **A3 Geometry Nodes** : distribution surface Random/Poisson et VDB sparse MT19937, spline/longueur/cyclicité/Bézier/NURBS f32, sweep/caps, triangulation/subdivision topologique, instances réalisées, réparation ciblée des jonctions T du CSG. 22/25→62/65→65/65 sans hausse des seuils. Tilt/rotation corrigés, NURBS cycliques erreur 0, CSG concave Euler 0→2 (Blender 2), arêtes ouvertes 6→0. 27 exacts, 30 numériques, 8 qualité ; max abs final 7,737314182687527e-7. 6 tests ciblés, 13 classes PARTIAL/77 UNTESTED sur 90.
- **A4 Alembic/VDB** : hiérarchie/Xform, courbes Bézier/NURBS, propriétés par coin/points, séquences physiques/logiques, arbre sparse 5/4/3, affine, métadonnées et codecs, multi-grid scalar/vector/integer/bool. 77→98 assertions sans écart (74 Blender/OpenVDB, 11 SDK Alembic, 13 contrôles natifs), 50 unitaires historiques + 5 nouveaux. HalfFloat source 4,127299785614014→4,12890625 réellement encodé et lu.
- **A5 FBX/USD** : six ordres Euler, pivots/axes/unités, pose/bind, LBS, morphs, clips/stacks et interpolation, composition USD bornée et SkelAnimation USDC half/quaternions. 51/59→77/77, huit écarts couleur sRGB/normales short2/bind/scale inheritance corrigés aux mêmes seuils. 41 exacts, 36 numériques, max abs 1,4101868579724508e-5 ; 5 tests ciblés.
- **A6 opérateurs** : permutations UV, poids levels/invert/quantize/normalize/normalize_all/clean, shape_key_clear conservant les blocs ; ancien noyau 4/42 contre 42/42 exacts, 39 positifs + trois négatifs ; six échanges MCP stdio séparés. R2 supprime le faux succès brush.asset_revert, refus & état inchangé vérifiés, 11 tests ciblés. Catalogue runtime : 2499/2499 IDs, 2200 déclarés IMPLEMENTED, 239 UNSUPPORTED, 60 DISCOVERED. Seuls neuf IDs ont une preuve différentielle partielle dans ce lot ; 2190 autres déclarés implémentés non indépendamment vérifiés ici, 1 approximation text.to_3d_object.

Les anciens bancs Nodes 20/20, IO 21/21 et quad 3/3 passent. Le défaut legacy SampleNearestSurface est corrigé : l’entrée Output=Value et le champ implicite restent compatibles. L’ancienne erreur de compilation transitoire concurrente VDB n’est pas un échec final.

## 3. Performances mesurées (périmètres distincts)

- **quad** : R2 verified 0.004–0.303 s per fixture, RSS including process 6.5–9.3 MiB; R3 paired quality evidence separately archived.
- **fields** : 16,384 points: diagnostic Rust 8.35/7.72 ms vs Blender 18.17/18.51 ms including fixture preparation; different scopes.
- **volumes** : local under load: Blender build 19.04 s, Rust first pass 2.59 s, Blender reopen 7.38 s, second Rust pass 0.45 s; non-comparable stages.
- **rigs** : dev LBS 32 joints × 8192 vertices × 4 influences median 9.379 ms, seven runs.
- **operators** : R1 operation fixture median Blender 0.207 ms vs Rust MCP 0.066 ms, excludes setup; no production throughput claim.
- **geomnodes** : final replay wall time 81.781 s includes build/launch; not solver benchmark.

Ces mesures, certaines en dev et sous charge, ne sont pas un benchmark de débit global face à Blender. Les max d’erreur distincts et les unités mixtes du quad sont dans les JSON détaillés, sans agrégat illégitime.

## 4. Fichiers et reproductibilité

Fichiers créés/modifiés selon les périmètres et les antécédents identifiés, le répertoire original n’était pas un dépôt Git. SHA-256 des fichiers de code/test dans `mapping/codex_swarm_6_summary.json`. Les fichiers Gemini réservés n’ont pas été modifiés ; le projet public a été préparé dans une copie séparée, sans upstream ni caches.

### quad
**modified (1)** : `crates/aether_geometry/src/quad_remesh.rs`

**created (11)** : `crates/aether_geometry/examples/codex_quad_advanced.rs`, `crates/aether_geometry/src/quad_remesh/cut.rs`, `crates/aether_geometry/src/quad_remesh/field.rs`, `crates/aether_geometry/src/quad_remesh/matching.rs`, `crates/aether_geometry/src/quad_remesh/reduce.rs`, `crates/aether_geometry/src/quad_remesh/transfer.rs`, `crates/aether_geometry/src/quad_remesh/transition.rs`, `crates/aether_geometry/tests/codex_quad_advanced.rs`, `docs/VALIDATION_CODEX_QUAD_ADVANCED.md`, `mapping/codex_quad_advanced_parity_report.json`, `tests/differential/verify_codex_quad_advanced.py`

### fields
**modified (2)** : `crates/aether_nodes/src/fields.rs`, `crates/aether_nodes/src/zones.rs`

**created (13)** : `crates/aether_nodes/examples/codex_fields.rs`, `crates/aether_nodes/src/codex_fields/capture.rs`, `crates/aether_nodes/src/codex_fields/circuit.rs`, `crates/aether_nodes/src/codex_fields/foreach.rs`, `crates/aether_nodes/src/codex_fields/mod.rs`, `crates/aether_nodes/src/codex_fields/normals.rs`, `crates/aether_nodes/src/codex_fields/route.rs`, `crates/aether_nodes/src/codex_fields/spatial.rs`, `crates/aether_nodes/src/codex_fields/state.rs`, `crates/aether_nodes/tests/codex_fields.rs`, `docs/VALIDATION_CODEX_FIELDS_ZONES.md`, `mapping/codex_fields_zones_parity_report.json`, `tests/differential/verify_codex_fields_zones.py`

### geomnodes
**modified (4)** : `crates/aether_nodes/src/catalog_geom.rs`, `crates/aether_nodes/src/catalog_vol_inst.rs`, `crates/aether_nodes/src/curve_eval.rs`, `crates/aether_nodes/src/sampling.rs`

**created (16)** : `crates/aether_nodes/examples/codex_geometry.rs`, `crates/aether_nodes/src/codex_geometry/boolean_seams.rs`, `crates/aether_nodes/src/codex_geometry/distribute.rs`, `crates/aether_nodes/src/codex_geometry/instances.rs`, `crates/aether_nodes/src/codex_geometry/nurbs.rs`, `crates/aether_nodes/src/codex_geometry/polyline.rs`, `crates/aether_nodes/src/codex_geometry/subdivide.rs`, `crates/aether_nodes/src/codex_geometry/sweep.rs`, `crates/aether_nodes/src/codex_geometry/topology.rs`, `crates/aether_nodes/src/codex_geometry/volume.rs`, `crates/aether_nodes/tests/codex_geometry.rs`, `docs/VALIDATION_CODEX_GEOMETRY_NODES.md`, `mapping/codex_geometry_nodes_inventory.json`, `mapping/codex_geometry_nodes_parity_report.json`, `mapping/codex_geometry_nodes_parity_report_R2_diagnostics.json`, `tests/differential/verify_codex_geometry_nodes.py`

### volumes
**modified (6)** : `crates/aether_io/src/alembic.rs`, `crates/aether_io/src/alembic_seq.rs`, `crates/aether_io/src/blosc.rs`, `crates/aether_io/src/ogawa_scene.rs`, `crates/aether_io/src/openvdb.rs`, `crates/aether_io/src/vdb_dense.rs`

**created (7)** : `crates/aether_io/examples/codex_volumes.rs`, `crates/aether_io/src/codex_volumes/ogawa_index.rs`, `crates/aether_io/src/codex_volumes/sparse_io.rs`, `crates/aether_io/tests/codex_volumes.rs`, `docs/VALIDATION_CODEX_ALEMBIC_VDB.md`, `mapping/codex_alembic_vdb_parity_report.json`, `tests/differential/verify_codex_alembic_vdb.py`

### rigs
**modified (7)** : `crates/aether_io/src/fbx_binary.rs`, `crates/aether_io/src/fbx_import.rs`, `crates/aether_io/src/usda.rs`, `crates/aether_io/src/usdc.rs`, `crates/aether_io/src/usdc_anim.rs`, `crates/aether_io/src/usdc_composition.rs`, `crates/aether_io/src/usdc_ext.rs`

**created (13)** : `crates/aether_io/examples/codex_rigs.rs`, `crates/aether_io/src/codex_rigs/advanced.rs`, `crates/aether_io/src/codex_rigs/blender_normals.rs`, `crates/aether_io/src/codex_rigs/fbx_clips.rs`, `crates/aether_io/src/codex_rigs/fbx_layers.rs`, `crates/aether_io/src/codex_rigs/fbx_layers_read.rs`, `crates/aether_io/src/codex_rigs/fbx_models.rs`, `crates/aether_io/src/codex_rigs/fbx_skin.rs`, `crates/aether_io/src/codex_rigs/usdc_skel_anim.rs`, `crates/aether_io/tests/codex_rigs.rs`, `docs/VALIDATION_CODEX_FBX_USD_ADVANCED.md`, `mapping/codex_fbx_usd_advanced_parity_report.json`, `tests/differential/verify_codex_fbx_usd_advanced.py`

### operators
**modified (4)** : `crates/aether_mcp/src/ops_wave139.rs`, `crates/aether_mcp/src/route_index.rs`, `mapping/wave84_operator_audit.json`, `tools/audit_operators.py`

**created (8)** : `crates/aether_mcp/examples/codex_operators.rs`, `crates/aether_mcp/src/ops_codex_advanced.rs`, `crates/aether_mcp/tests/codex_operators.rs`, `docs/VALIDATION_CODEX_OPERATORS.md`, `mapping/codex_operator_audit.json`, `mapping/codex_operators_parity_report.json`, `tests/differential/verify_codex_operators.py`, `tools/codex_operator_audit.py`

### coordinator
**modified (3)** : `crates/aether_nodes/src/catalog.rs`, `crates/aether_mcp/src/lib.rs`, `crates/aether_mcp/src/ops_wave162.rs`

**created (14)** : `docs/AUDIT_CODEX_GLOBAL_REMAINING.md`, `docs/VALIDATION_CODEX_SWARM_6.md`, `mapping/codex_global_remaining_audit.json`, `mapping/codex_operator_r1_evidence/codex_operator_audit.json`, `mapping/codex_operator_r1_evidence/codex_operators_parity_report.json`, `mapping/codex_swarm6_agent_evidence/codex_alembic_vdb_parity_report.json`, `mapping/codex_swarm6_agent_evidence/codex_fbx_usd_advanced_parity_report.json`, `mapping/codex_swarm6_agent_evidence/codex_fields_zones_parity_report.json`, `mapping/codex_swarm6_agent_evidence/codex_geometry_nodes_parity_report.json`, `mapping/codex_swarm6_agent_evidence/codex_quad_advanced_parity_report.json`, `mapping/codex_swarm_6_execution.json`, `mapping/codex_swarm_6_remaining.json`, `mapping/codex_swarm_6_summary.json`, `tests/differential/verify_codex_swarm_6.py`

**replayed_existing_reports (3)** : `mapping/codex_nodes_parity_report.json`, `mapping/codex_io_parity_report.json`, `mapping/codex_quad_remesh_parity_report.json`

Commandes exactes de validation depuis la racine :
```powershell
cargo test -p aether_geometry -p aether_nodes -p aether_io -p aether_modifiers -p aether_mcp --target-dir target/codex_verify --quiet
python tests/differential/verify_codex_nodes.py
python tests/differential/verify_codex_io.py
python tests/differential/verify_codex_quad_remesh.py
python tests/differential/verify_codex_quad_advanced.py
python tests/differential/verify_codex_fields_zones.py
python tests/differential/verify_codex_geometry_nodes.py
python tests/differential/verify_codex_alembic_vdb.py
python tests/differential/verify_codex_fbx_usd_advanced.py
python tests/differential/verify_codex_operators.py
python tools/codex_operator_audit.py
```

Ou `python tests/differential/verify_codex_swarm_6.py`. Résultat portable détaillé : `mapping/codex_swarm_6_execution.json` ; SHA du résultat brut local : `b7d28459d062cb99c8c85fb64bb9864742ae6a7847fec06a5162f1440e2a2aae`. Les preuves agents antérieures sont archivées sous `mapping/codex_swarm6_agent_evidence/` et `mapping/codex_operator_r1_evidence/`.

## 5. Limites et priorités

- Quad : six cas partiels; améliorer budgets sur Suzanne/UV-poids, orientations et qualité. Champ/singularités/contraintes de QuadriFlow exact non portés intégralement.
- Nodes : n-gons généraux, normales custom, autres types d’attributs, graphes .blend arbitraires, Bake/Foreach génériques, texture/shader/instances partiellement réalisés.
- Formats : Blosc2/v3, HalfFloat écriture, cartes VDB non affines, familles Alembic et hiérarchie arbitraries; FBX binds arbitrairement orientés à l’export, tangentes cubiques/pondérées, mélange layers et composition USD générale.
- Opérateurs : vérification réelle du catalogue, contextes modal/UI et sauvegardes rigoureuses; 239 refus et 60 non routés; approximation text et manque de provenance brush documentés.
- Rendu/GPU et projet complet : travaux Gemini distincts ; ne pas assimiler les neuf bancs et cinq crates à l’intégralité de Blender. L’audit global actuel recense 34 sous-systèmes et neuf priorités dans `docs/AUDIT_CODEX_GLOBAL_REMAINING.md`, dont moteur de scène, rendu interactif, formats, simulation, édition et audio/VSE.

Voir `mapping/codex_swarm_6_remaining.json` pour les prochaines priorités classées et les limites. Première publication vérifiée : `dea4d26d5eb541241a963665fbbdd35ceceb95fe` sur `main` du dépôt `Shunikai972/blender-qae`. Les résultats de ce replay seront publiés dans un second commit, sans modifier la source locale Gemini.

---

# AETHER — Validation Codex Swarm 6

**Historique des checkpoints (avant le résultat final ci-dessus).** Six agents réellement lancés, GPT-6.2 Astra Ultra. Référence Blender 5.2.2 LTS d13f752e3b9c4f8c261cda552b1021f8bcc0382c.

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
