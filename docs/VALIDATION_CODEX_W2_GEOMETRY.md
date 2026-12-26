# W2 A1 — Modélisation, attributs, cages et sculpture

Référence Blender 5.2.2 LTS `d13f752e3b9c`. Inventaire atomique de départ : `mapping/codex_w2_geometry_ledger.json`. Ce lot n'édite pas les fichiers de suivi Gemini, le code GPU/rendu, les autres crates ni le dispatch MCP.

## Tranche W2-1

* `aether_geometry::edit_provenance` construit un mesh à partir d'une ancestry explicite point, polygon et loop. Les données continues interpolent les poids ; int/bool suivent le contributeur dominant, attribution d'un edge source par support commun aux deux sommets (type-default si arête nouvelle). Préserve plusieurs UV indépendantes par face avec coutures, groupes, couleurs, matériaux, shape keys et régions nommées. Refus explicite des tailles et domaines invalides, pas de simple nearest-neighbor où le parent topologique est connu.
* `aether_bmesh::modal_w2` : loopcut sur l'ensemble d'une bande de quads en passant par les arêtes opposées ; fractions orientées et plusieurs cuts par arête sans T-junction. Refuse non-manifold, nonquad et strip croisés non résolus. Knife-plane produit des faces séparées et transfère les corner data ; limité à deux intersections d'un polygone. Vertex slide à rails explicites avec clamp, preview non cumulative. Ce sont des noyaux mathématiques, **pas** des gestes écran/rejeu modal complet Blender.
* `rect_chart_w2` détecte un chart quadrangulaire rectangulaire plan à orientation et matériaux cohérents, examine les coutures UV, Euler, incidences, frontière géométrique et aire. Une seule grande plaque permet de satisfaire un nouveau budget plutôt que de conserver le plancher des plaques triangulées. Cette méthode modifie l'échantillonnage de la frontière mais non son contour. Le mode protégé des surfaces triangulées historique reste inchangé.
* `aether_modifiers::cage_w2`: cage fermée, une seule composante, poids positifs maximum-entropie avec partition de l'unité et précision affine. Le solveur de Newton de la covariance est borné. Les points frontière utilisent les coordonnées barycentriques du triangle touché. Les points hors cage, le bind périmé ou une topologie de cage modifiée sont refusés. **Schéma indépendant**, pas la liaison harmonic de Blender. Second bind triangle-surface stocke le triangle effectivement trouvé (incluant second triangle d'un quad) et les coordonnées barycentriques complètes plus hauteur ; refuse topology mismatch. Les non-affines/surface deform Blender multivoisins restent ouverts.
* `aether_sculpt::dyntopo_w2` : scinde les arêtes trop longues par critère de détail local avec motifs 1/2/3 arêtes, masque interpolé et attributs de provenance ; contractions locales courtes et protégées par condition de lien, non-retournement et anneaux indépendants ; limite de passages et taille. Collapse n'est pas appliqué lorsque des axes de symétrie explicites sont requis (les splits sont symétriques si l'entrée l'est). Stroke-path échantillonne à distance curviligne constante au travers du moteur de dabs existant ; annulation possible en abandonnant la preview.
* Les APIs existantes ne sont pas supprimées afin de préserver les callers. Les nouvelles routes doivent passer les paramètres explicites, propager les erreurs et vérifier undo/cancel ; A6 a reçu les signatures, l'intégration MCP est distincte.

## Sources inspectées

* `source/blender/bmesh/operators/bmo_subdivide.cc`, `bmo_subdivide_edgering.cc` ; `bmo_bisect_plane.cc` (wrapper BM_mesh_bisect_plane et clear_inner/outer) ; `source/blender/editors/transform/transform_mode_vert_slide.cc` (projection région et choix de direction par pointeur; l'entrée explicite native ne prétend pas simuler cette UI).
* `source/blender/modifiers/intern/MOD_meshdeform.cc`, `MOD_surfacedeform.cc` ; la liaison harmonic, les cellules de grille dynamique et les paires de targets sont distinctes de notre moteur de coordonnées positives.
* QuadriFlow `extern/quadriflow/`, opérateur `object_remesh.cc` au checkpoint R3.
* Sculpture : moteur de dabs du projet, et contexte réel Blender sculpt/dyntopo. Le test background qui passe en mode SCULPT puis appelle dynamic_topology_toggle/detail_flood_fill provoque une violation d'accès Blender lui-même, exit 3221225477. Il est lancé dans un processus isolé à part ; ni l'échec ni le contexte requis ne deviennent des succès de parité.

## Quad partiels d'origine : caractérisation réelle des graines

`tests/differential/verify_codex_w2_geometry_seed_probe.py`, rapport `mapping/codex_w2_geometry_seed_probe.json`. Quatre graines (0,1,7,23), mêmes paramètres et formes source. Le native n'est pas utilisé pour ces mesures.

| Entrée | Cible | Comptages Blender par graine | Composantes/Euler |
|---|---:|---|---|
| UV sphere | 249 | 212, 203, 200, 242 | 1/2 |
| Concave | 96 | 80, 80, 85, 80 | 1/1 |
| XYZ asymétrique | 255 | 288, 384, 288, 320 | 8/16 tous, contre source 1/2 |

Le problème de séparation XYZ dans l'oracle, et le comportement de budget indicatif, sont reproductibles ; ne pas chercher à reproduire une rupture topologique pour verdir une comparaison. Les résultats restent PARTIAL lorsque le seuil de 10% ou l'invariant topologique de référence n'est pas satisfait. L'objectif de forme du tore et le budget Suzanne restent des divergences à résoudre.

## Reproduction et résultat vérifié W2-1

Bootstrap PowerShell AETHER, `--target-dir target/codex_w2_geometry`, jobs=2, debug tests=0.

```powershell
cargo test --offline --target-dir target/codex_w2_geometry -p aether_geometry -p aether_bmesh -p aether_modifiers -p aether_sculpt --lib --tests
python tests/differential/verify_codex_w2_geometry.py
python tests/differential/verify_codex_w2_geometry_quad.py
python tests/differential/verify_codex_w2_geometry_seed_probe.py
```

Le test A/B optionnel utilise `--compare-existing` pour faire tourner l'ancien exécutable de target/codex_quad sur la même entrée et référence avant le lien de W2. Les preuves archivées comparent bien les deux binaires sur les mêmes fixtures. Ne pas reconstruire l'ancien binaire si on veut conserver sa provenance.

**44/44 tests Rust** : 9 BMesh, 22 geometry, 8 modifiers, 5 sculpt. Tous les exemples ont été exécutés. Banc `mapping/codex_w2_geometry_modal_cage_detail.json` :

| Cas | Statut | Erreur absolue max (données float non arrondies) | Périmètre |
|---|---|---:|---|
| loopcut | NUMERICAL_MATCH | 3,97364298e-8 | bande quad ouverte, 2 coupes ; POINT float et UV |
| knife | NUMERICAL_MATCH | 1,19209287e-9 | bisect_plane, découpe effective en 8 faces ; POINT et UV |
| slide_kernel | NUMERICAL_MATCH | 0 | interpolation de rail explicite vs bmesh.utils.edge_split ; modal lui-même non prouvé |
| meshdeform | NUMERICAL_MATCH | 1,59048962e-6 | vrai bind MeshDeform, precision=5, 3 points et cage cubique, déformation affine ; solveur indépendant |
| detail_split | NUMERICAL_MATCH | 0 | vraies subdivisions BMesh suivies de triangulation Blender, 7 triangles ; masque interpolé |
| detail_split_raw | PARTIAL | positions identiques | Le premier banc exact a échoué : Blender BMesh brut 6 faces dont un quad contre 7 triangles natifs ; résultat brut et premier échec conservés. Une triangulation Blender distincte donne l'exercice comparable, sans modifier la tolérance. |
| dyntopo_context | CONTEXT_REQUIRED | n/a | Blender headless exit 3221225477 ; next test nécessite un viewport/sculpt context réel. Pas de relance en boucle ni d'équivalence PBVH déclarée. |

Le tri par position arrondie n'est qu'une clé de correspondance. Les erreurs rapportées sont calculées sur les valeurs flottantes d'origine ; tolérances, topologies et attributs de référence également inspectés. Les résultats ne valident pas tout le modal ou tous les types de cages.

**Quad, 12 fixtures réelles appariées R3 vs W2** : 7 QUALITY_COMPARISON, 5 PARTIAL, 0 FAILED. Nouveau chart planaire : UV/poids cible 121 passe de 186 à 121 quads, aspect moyen 5,25 à 1, erreur poids 2,7093e-8, les deux UV sont conservées ; grille ouverte cible 175 passe de 186 à 169, aspect 5,25 à 1. Les autres dix sorties natives gardent leurs mesures géométriques. Les 5 PARTIAL restent : tore (3 normales opposées diagnostiquées), Suzanne (712/450), XYZ (référence disjointe, erreur de budget ; natif 248/255 et miroir exact), UV sphere/concave (référence hors tolérance budget). Les 4 graines documentent ces divergences de référence sans toucher aux seuils.

Étapes suivantes : réduction diagonale de maillage tout-quad avec condition de lien et contrôles topologiques ; optimisation du tore sans inversion ou perte de qualité ; multires contrôlé par niveau et attrs ; cages non affines, chaînes et surface-normales ; BMesh exact non-manifold/booleans. La compilation de leurs nouvelles sources doit être coordonnée avec les agents dépendants. Les fonctions modales historiques MCP n'ont pas encore toutes été remplacées ; aucun succès de routage n'est revendiqué par A1.

## W2-2 — Multires hiérarchique, chaînes, surface et expérience diagonale

`aether_modifiers::multires_w2` conserve une base et des résidus par niveau de contrôle Catmull-Clark ; les edits d'un niveau inférieur se propagent sans écraser les résidus stockés plus haut. Attributs POINT linéaires, UV interpolés séparément sur chaque face, edges/regions d'après ancestry. La topologie est vérifiée à chaque edit. L'édition de la surface affichée résout les stencils de limite par CGLS (opérateur sparse et son adjoint) et ne valide que lorsque le résidu avant commit est sous tolérance. Ce stockage objet-espace n'est pas le stockage grille tangent-space CCG/PBVH de Blender. Le premier Richardson n'a pas convergé à 1e-10 ; la nouvelle méthode atteint le seuil sans changer sa valeur et le test unitaire l'impose.

Le stack checked enchaîne les ModifierSpec exécutés, enregistre les disabled et détecte la rupture d'identité dès que la connectivité change. Pas de prétention d'identité cage exacte après une modification topologique.

**48/48 Rust** = 44 historiques W2-1 + 4 multires W2-2 (contrôle hiérarchie et préservation de résidu, UV/attrs et coutures, ordre/disabled de stack, convergence surface). `tests/differential/verify_codex_w2_geometry_multires.py` / `mapping/codex_w2_geometry_multires.json` :

| Blender réellement invoqué | Statut | Erreur absolue maximale sur positions originales |
|---|---|---:|
| level1 | NUMERICAL_MATCH | 1.78813934e-07 |
| level2 | NUMERICAL_MATCH | 1.78813934e-07 |
| reshape | NUMERICAL_MATCH | 1.78814427e-07 |
| stack | NUMERICAL_MATCH | 2.81863742e-07 |
| surface | NUMERICAL_MATCH | 1.43051148e-07 |

Multires niveaux 1 et 2 : cube Catmull-Clark; Blender reshape sur point le plus haut (+0,08), vrai modifier appliqué en headless. Stack : Array 2 avec offset 3, Subsurf explicitement désactivé puis Smooth 0,2 ×2. Surface : surface deform réellement bind sur plane quad et translation (incluant projection sur la seconde moitié du quad). Ces cas ne couvrent pas encore crease, sculpt multigrilles arbitraire, import MDisps, surfaces non affines ni tous les états cage du viewport.

**Expérience diagonale rejetée et restaurée.** `mapping/codex_w2_geometry_quad_second.json` archive les 12 paires, le hash/module source complet expérimental et la décision : contraction par paires de sommets opposés sur quads, condition de lien commune, 712→666 quads Suzanne pour 450, mais augmentation Hausdorff source→mesh de 0,0744 et mesh→source de 0,0572, +0,205 aspect moyen, -0,111 volume. Les autres cas inchangés. Le gain de densité ne justifie pas la dégradation. Activation supprimée et 48 tests après restauration. Les 5 PARTIAL du résultat W2-1 sont toujours les limites production.

À traiter : garde BSP historique (arrêt explicite plutôt que perte de fragments à profondeur>48), nonmanifold exact/repair, champ/quad qualité du tore et budget Suzanne, cages non affines, sculpt modal/PBVH et attrs plus étendues.

## W2-3 — Boolean checked, profondeur et fragmentation

`aether_modifiers::advanced::apply_boolean_csg_checked` et `apply_boolean_csg_with_limits` renvoient Result. Ancien BSP : `add_polys` abandonnait silencieusement les fragments quand depth>48. Nouvelle propagation Result de build, split/clip, assemblage. Limite par défaut 256 de profondeur, paramètre borné à 384 ; budget cumulatif de vertices traités 16M, borné à 32M. Tests forcés max_depth=1 puis work_vertices=1 : erreur attendue et deux entrées inchangées. Tessellation par oreilles des faces non convexes/non planes, recalcul des normales indépendamment des caches d'entrée, reconformation des T-junctions après weld, contrôle final watertight/manifold. Slots de matériaux et smooth portés par fragments ; transfert des UV/attributs CSG complet restant ouvert. La compatibilité tuple ancienne renvoie la source avec une note ERROR si la voie checked échoue ; les routes MCP et GN doivent propager l'erreur checked avant commit. A3 et A6 informés.

La méthode reste BSP flottante, non l'algorithme exact Blender. Elle exige deux volumes fermés sauf les entrées vides définies ; le mode hole-tolerant sur surfaces ouvertes de Blender produit des surfaces ouvertes et exige une autre sémantique. Les trois cas correspondants restent PARTIAL, jamais notés comme succès.

**51/51 Rust RC0** après ajout de trois tests Boolean, les 48 autres passent. Banc réel `tests/differential/verify_codex_w2_geometry_bsp.py` / `mapping/codex_w2_geometry_bsp.json` : 15 appels Exact Boolean sur **mêmes** coordonnées sources exportées avant modification ; 12 NUMERICAL_MATCH (volume/aire/incidences), 3 PARTIAL ouvert, 0 FAILED.

| cas | statut | écart volume absolu | écart aire absolu |
|---|---|---:|---:|
| overlap_UNION | NUMERICAL_MATCH | 0 | 3.7313e-07 |
| overlap_INTERSECT | NUMERICAL_MATCH | 1.7764e-15 | 3.7313e-07 |
| overlap_DIFFERENCE | NUMERICAL_MATCH | 1.7764e-15 | 1.1921e-07 |
| touching_UNION | NUMERICAL_MATCH | 0 | 0 |
| touching_INTERSECT | NUMERICAL_MATCH | 0 | 0 |
| touching_DIFFERENCE | NUMERICAL_MATCH | 8.8818e-16 | 0 |
| disjoint_UNION | NUMERICAL_MATCH | 0 | 0 |
| disjoint_INTERSECT | NUMERICAL_MATCH | 0 | 0 |
| disjoint_DIFFERENCE | NUMERICAL_MATCH | 8.8818e-16 | 0 |
| open_UNION | PARTIAL | — | — |
| open_INTERSECT | PARTIAL | — | — |
| open_DIFFERENCE | PARTIAL | — | — |
| dense_closed_UNION | NUMERICAL_MATCH | 9.9263e-11 | 1.1119e-06 |
| dense_closed_INTERSECT | NUMERICAL_MATCH | 9.1409e-10 | 1.4834e-07 |
| dense_closed_DIFFERENCE | NUMERICAL_MATCH | 9.9265e-11 | 2.7855e-07 |

Attention : les comptes/partition de polygones peuvent différer même avec le même volume, aire et manifold. Aucun statut de parité exacte topologique arbitraire.

## W2-4 — Contexte sculpture débloqué, masque, détail et knife concave

Le précédent crash Blender headless exit 3221225477 est préservé dans les preuves W2-1. En étudiant le workflow historique réel W108, la préparation avant SCULPT s'avère manquer `bpy.ops.ed.undo_push()`. La sonde positive initialise l'undo dans le vrai workflow Blender avant mode SCULPT. Les appels `mask_filter`, `dynamic_topology_toggle`, et `detail_flood_fill` renvoient FINISHED. Il ne s'agit pas d'une référence synthétique ni de masquage du crash précédent.

**53/53 tests Rust RC0** après deux tests nouveaux, et les 51 précédents. All-targets --locked quatre crates RC0 sans avertissement.

- `mask_filters_w2::filter_mesh_mask` : opérateur mesh mask_filter six variantes SMOOTH, SHARPEN, GROW, SHRINK, CONTRAST_INCREASE, CONTRAST_DECREASE. Calculs Jacobi de voisinage, exclusion des faces cachées, maintien des valeurs des sommets cachés. Formules f32 de `sculpt_filter_mask.cc`, dont le gain/offset de contrast decrease effectivement retourné par la version 5.2.2 (pas une formule 'corrigée' d'après le libellé). Mode auto itérations n/50000+1, limites travail et validation paramètres. 12 vrais bpy.ops.sculpt.mask_filter : toutes 12 NUMERICAL_MATCH, erreur max 8,499069215e-8 pour tolérance 1e-6. Cases visibles/cachées indépendantes, 2 itérations. `mapping/codex_w2_geometry_mask.json`.
- `knife_plane` traite maintenant plusieurs chords dans une face planaire simple concave. Les intersections proprement traversantes sont ordonnées le long de la droite coupe/face, reliées en segments de l'intérieur puis en cycles orientés de chaque demi-espace. La provenance POINT/CORNER et matériaux reste celle des corners/parents d'origine. Le banc BMesh bisect d'un U (4 intersections, 3 faces) donne mêmes positions/mêmes polygones, aire exacte 10, Euler1. NUMERICAL_MATCH. Les chevauchements coplanaires ambigus, les n-gones auto-intersectants/non planaires ne sont pas déclarés couverts. `mapping/codex_w2_geometry_knife_concave.json`.
- `adaptive_detail_constant`: la formule officielle constante est max_edge=1/(resolution*uniform_object_scale), min_edge=0,4×max. La même géométrie d'entrée, dumpée avant opérations Blender, est fournie au solveur natif (12 passes max, split/collapse contrôlé). Les 3 vrais Dyntopo detail_flood_fill sont QUALITY_COMPARISON, et non NUMERICAL_MATCH/PBVH.

| Résolution | Edge max demandé | Faces AETHER / Blender | Edge max AETHER / Blender | Hausdorff max* AETHER / Blender |
|---:|---:|---:|---:|---:|
| 4 | 0.25 | 1280 / 1288 | 0.154511 / 0.225396 | 1.35141e-07 / 0.0132037 |
| 8 | 0.125 | 5120 / 5156 | 0.0772553 / 0.115881 | 1.46001e-07 / 0.0066018 |
| 12 | 0.0833333 | 5120 / 7680 | 0.0772553 / 0.0772553 | 1.46001e-07 / 1.89807e-07 |

*Distances bidirectionnelles échantillonnées entre sortie et source, pas borne supérieure continue. Les deux sorties pour chaque cas sont fermées, triangulaires, Euler2, composante1, volume orienté positif, sans arête d'incidence incorrecte. Les maxima d'arête atteignent le critère de détail demandé. L'entrée ico sphere a 80 triangles. **À résolution 12, 5120 vs 7680 faces : l'égalité de topologie/densité est clairement absente.** Le scheduler indépendant n'affine plus après avoir satisfait le seuil tandis que Blender gère les opérations PBVH individuellement et produit plusieurs zones de densité ; ce comportement doit encore être reproduit/étudié (queue locale, interactions split/collapse, interpolation de normales, mises à jour PBVH, strokes locaux et symétrie). Les tests positifs W2-1 couvrent les contractions natives sur grille, mais les icospères constantes n'ont pas nécessité de collapse.

Inventaire RNA Brush vivant Blender 5.2.2 : 32 types, consignés dans `mapping/codex_w2_geometry_brush_inventory.json` et atomisés dans ledger. Les variantes avec anciennes validations ciblées restent PARTIAL, les autres UNTESTED. Les six filtres sont les outils de masque, pas une preuve de couverture des 32 brosses. Exposition MCP à intégrer/valider par A6; les signatures et risques d'ancien singleton dyntopo_enabled transmis.

## W2-5 - Filtres de mesh, edge slide, Face Sets et orientation du tore

**56/56 tests Rust** : 11 BMesh, 22 geometry, 15 modifiers, 8 sculpt. All-targets --locked RC0. Le replay geometry 22/22 après restauration du candidat d'orientation conserve la sortie production précédente.

- `aether_sculpt::mesh_filters_w2::mesh_filter_local` : stage explicite local à partir des mesh filters SCALE, INFLATE, SPHERE, SMOOTH. 8/8 NUMERICAL_MATCH pour le cube masqué, axes X/Z, une/deux itérations, vrai `bpy.ops.sculpt.mesh_filter`, erreur maximale 1,2989812514518917e-7. `mapping/codex_w2_geometry_mesh_filters.json`. Autres filtres, orientations monde/view, contexte modal et autres backends PBVH restent ouverts.
- `aether_bmesh::modal_w2::edge_slide` : rails et extrémités explicites, sélection indépendante, interpolation proportionnelle signée et longueur Even/Flip. Les quatre vrais `bpy.ops.transform.edge_slide` donnent une erreur coordonnée exactement zéro. `mapping/codex_w2_geometry_edge_slide.json`. Ce stage ne prétend pas résoudre/sélectionner toutes les boucles à partir d'un curseur ou d'un viewport arbitraire.
- `aether_sculpt::face_sets_w2::draw_face_sets_dab` : mutation FACE avec id explicite et couverture pondérée par masque, uniquement les faces éligibles. Asset Blender Face Set Paint, type DRAW_FACE_SETS, undo initialisé. Les cinq paramètres de masque sur une face donnent EXACT_MATCH. Le cas `multi_viewport` sur grille reste PARTIAL : couverture du viewport de Blender pas reproduite, pas de sortie ajustée aux références. `mapping/codex_w2_geometry_face_sets.json`.
- Candidat natif de correction d'orientation du tore : 3 normales opposées deviennent 0, 240 quads conservés, distances échantillonnées max 0,1650 vers 0,1468 et 0,1228 vers 0,1035 ; aspect et aire améliorés. Néanmoins erreur relative de volume 0,1003874 vers 0,10863155. **Expérience refusée pour production.** `mapping/codex_w2_geometry_torus_orientation.json` conserve le résultat candidat et la décision. Pas d'activation automatique, auxiliaire de diagnostic seulement. `mapping/codex_w2_geometry_quad_r5.json` vérifie 7 QUALITY_COMPARISON, 5 PARTIAL, 0 FAILED après restauration, aucun seuil assoupli. Les mêmes 5 lacunes demeurent.

Signatures natives envoyées à A6. Le lien MCP réel et les états de scène/viewport doivent être validés indépendamment, et non déduits des succès des noyaux.

## W2-6 - Scene Project et Erase Multires Displacement

**59/59 tests Rust** : 11 BMesh, 22 geometry, 16 modifiers, 10 sculpt. Quatre crates all-targets --locked, deux exemples linked --locked, et suite --lib --tests RC0. Pas de modification des autres routes de géométrie.

`aether_sculpt::scene_project_w2::scene_project_dab` : stage native pour cibles évaluées dans les coordonnées de l'objet actif. Paramètres explicites de direction, rayon, seuil de distance, axes, masque, visibilités et facteur de stroke. Le BVH cherche hits le long du rayon, éventuellement l'inverse, compare distance absolue puis soustrait distance minimale signée avant d'appliquer les facteurs. Aucun déplacement en cas de miss. Avant BVH, géométrie/corners/longueur/indices, budget et convexité/planarité des cibles sont vérifiés. Les cibles concaves ou non planaires doivent être fournies avec tessellation vraie ; pas de fan invalide silencieux. Le test négatif polygonale concave exige erreur. L'asset réel Scene Project (SCENE_PROJECT), contexte sculpt undo, normale planaire, constante, pression 1, donne :

| Cas | Statut | Erreur coordonnée max |
|---|---|---:|
| down | NUMERICAL_MATCH | 0 |
| masked_offset | NUMERICAL_MATCH | 2,98023223e-9 |
| bidir_nearest | NUMERICAL_MATCH | 1,49011612e-8 |
| one_direction_above | NUMERICAL_MATCH | 0 |
| miss | NUMERICAL_MATCH | 0 |
| tilt | NUMERICAL_MATCH | 5,83816770e-8 |

Rapport `mapping/codex_w2_geometry_scene_project.json`. Choix automatique des cibles évaluées, contexte de rayons depuis matrices du viewport, symétrie et falloff arbitraire pas encore couverts par ce banc.

`MultiresControl::erase_surface_detail` : construit la surface limite sans résidu à partir de la base, applique les poids explicites et bstrength dans l'espace objet, puis résout la surface éditée avec le CGLS vérifié avant commit (tolérance 1e-10 dans le banc). Vrai Blender multires lvl1 sur cube fermé size0,2, clone de surface évaluée translaté +0,03 en Z, `bpy.ops.object.multires_reshape` FINISHED, clone retiré puis undo précédant SCULPT. Asset réel Erase Multires Displacement (DISPLACEMENT_ERASER) avec stroke constant plein rayon, compare rest/before/after des deux solveurs. Alpha=1 efface le déplacement (erreur max 1,93715095e-8), alpha=0,5 réduit de 25% (erreur max 2,30967998e-8). 2/2 NUMERICAL_MATCH, `mapping/codex_w2_geometry_displacement_erase.json`. Pas d'équivalence revendiquée du stockage Grid/PBVH et MDisps tangent-space, du contexte arbitraire ou de la topologie générale ; la précédente sonde plane sans détail a des conventions limite différentes.

Ledger : deux entrées de brosse progressent UNTESTED vers PARTIAL avec bancs numériques scindés. Signatures transmises à A6, pas de prétention de validation intégrée MCP avant tests spécifiques. Les scripts temporaires ont nettoyé leurs deux dossiers de référence, et les véritables sorties Blender sont conservées dans les JSON.

## W2-7 - Twist / Rotate et Topology Slide Brush

**61/61 tests Rust**, 11 BMesh, 22 geometry, 16 modifiers, 12 sculpt. Quatre crates all-targets --locked, exemple plus suite historique --lib --tests RC0. Le lot ajoute deux modules, sans autre mutation de noyaux.

`aether_sculpt::rotate_w2::dial_rotation` : le bouton de direction démarre au premier point au-delà du seuil de 5 pixels, conserve l'orientation initiale, déroule les passages +/-pi et retourne l'angle absolu signé. `rotate_dab` travaille sur les positions d'origine du stroke, avec Rodrigues autour de l'axe donné, angle × bstrength × facteur par sommet, axes verrouillables. Le vrai asset Twist, type ROTATE, source plane, masque et constante, rejoue trois gestes. Alpha est converti en bstrength alpha² dans le banc.

`aether_sculpt::topology_slide_w2::topology_slide_dab` : DRAG, PINCH, EXPAND, directions explicites normalisées depuis le stroke ou le centre et la position courante. Somme des influences des voisins connectés orientés avec la direction, facteurs calculés depuis l'origine du stroke, no-op premier pas. Vrai asset Relax Slide type TOPOLOGY, trois variantes, grille 16 sommets/9 faces et masque. Bstrength 2×alpha² pour ce geste en pression pleine.

| Cas | Statut | Erreur coordonnée max |
|---|---|---:|
| Twist quarter | NUMERICAL_MATCH | 7,45058060e-9 |
| Twist masked | NUMERICAL_MATCH | 2,62501658e-9 |
| Twist 450° avant alpha² | NUMERICAL_MATCH | 8,57589313e-9 |
| Twist ray-miss context | CONTEXT_REQUIRED | n/a |
| Relax Slide DRAG | NUMERICAL_MATCH | 2,69686018e-9 |
| Relax Slide PINCH | NUMERICAL_MATCH | 4,76255038e-9 |
| Relax Slide EXPAND | NUMERICAL_MATCH | 3,16731491e-9 |

`mapping/codex_w2_geometry_rotate_topology.json`. Le premier probe Twist avec `override_location=True` ne tourne pratiquement pas même si FINISHED : source PaintStroke::exec recalcule chaque location par rayon et peut sauter les misses. Ce cas est conservé CONTEXT_REQUIRED. Les positifs utilisent `override_location=False` pour rejouer positions de surface connues et écran/mouse events indépendants ; référence Blender et geste non synthétiques. Pas de parité complète du viewport, PBVH, alt-smooth relax ou symétrie arbitraire revendiquée. Le ledger marque ROTATE et TOPOLOGY PARTIAL au niveau global de leurs types ; signatures remises A6 pour validation intégrée.

## W2-8 - Layer state, persistent base et reset

**62/62 tests Rust** : 11 BMesh, 22 geometry, 16 modifiers, 13 sculpt ; all-targets --locked, exemple plus tests historiques liés RC0. Le seul nouveau noyau est `aether_sculpt::layer_w2::LayerState` (base des positions et normales explicites, displacement par sommet, état persistant ou local stroke). Pour les facteurs explicites incluant masque, accumulateur d += facteur × bstrength × (1,05 - |d|), clamp [-1+mask,1-mask]. Position courante déplacée vers base + normal × hauteur × d, avec facteur appliqué de nouveau. Invert avec persistent base : d réduit vers zéro, selon la formule Blender. Les données invalides/stale topology ne commettent pas de mutation.

Banc réel asset Layer type LAYER, pleine pression, rayon constant et masque. Nonpersistent 1 et 3 dabs ; persistent `bpy.ops.sculpt.set_persistent_base`, 2 dabs puis deux strokes distincts, le dernier mode INVERT. Positions et attr Blender `.sculpt_persistent_disp` comparées :

| Cas | Statut | Erreur coordonnée max | Erreur attr d |
|---|---|---:|---:|
| one | NUMERICAL_MATCH | 7,45058057e-10 | n/a |
| three | NUMERICAL_MATCH | 7,45058057e-10 | n/a |
| layer_hold_reset hauteur 0,008 | NUMERICAL_MATCH | 7,45058057e-10 | 2,61581421e-8 |
| large_persistent_context hauteur 0,08 | PARTIAL | 0,0118125007 | 0,147656236 |

`mapping/codex_w2_geometry_layer.json`. Le cas grande hauteur native donne encore un déplacement/reset ; Blender retourne FINISHED mais les 2e/3e strokes ne modifient ni les positions ni l'attr. Réapplication après retour mode Object/undo et save/reopen de fichier temporaire n'a pas résolu le contexte. Un essai avec mise à jour des matrices du viewport a crashé Blender background code 3221225477. La fixture positive de petite hauteur est un autre contexte, non un assouplissement du seuil ou une modification de la sortie du cas grand. Ces résultats ne prouvent pas le comportement persistent arbitraire, la sélection via viewport ni autres backends PBVH. Le type LAYER reste PARTIAL au niveau global.

Nudge/Thumb : sondes de référence réelles séparées `mapping/codex_w2_geometry_nudge_thumb_context.json`, 2 CONTEXT_REQUIRED, aucun Rust implémenté ni pass. Les assets Nudge et Thumb produisent un déplacement, mais le delta tangent prévu depuis la projection publique bpy_extras indépendante dans ce viewport headless donne un écart 1,82390213e-4 (probable état matrices/cache projection, diagnostic non démontré). Pas de récupération du delta par fit de la sortie ; les signatures/cas nécessitent contexte ray de l'éditeur réellement équivalent. Ledger conserve explicitement les deux statuts.

Signatures Layer persistent remises A6 pour futur test intégration ; cette suite est une preuve de noyau numérique, pas de routage MCP complet.

## W2-9 - Numeric transform.vert_slide, clamp réel et even/flip

**63/63 tests Rust** : 12 BMesh, 22 geometry, 16 modifiers, 13 sculpt. All-targets --locked + exemple lié et test historique +1 RC0.

Nouveau stage additif `aether_bmesh::modal_w2::transform_vertex_slide` : une destination de rail par sommet sélectionné, active_vertex explicite. L'opérateur réel Blender (transform_mode_vert_slide.cc) n'utilise pas les deux rails signés du helper historique. Pour le vrai clamp, le facteur est borné [0,1] et négatif ne déplace pas. Sans clamp, facteur négatif extrapole dans le sens opposé de la destination. Even = longueur de l'arête active × facteur, déplacement de cette distance sur chaque rail, sans brider séparément les autres longueurs ; Flipped mesure depuis destination. Le helper legacy `vertex_slide` reste intact pour la compatibilité des anciens appels et n'est pas revendiqué comme exact Blender dans les cas négatifs/Even/Flip.

Vrais `bpy.ops.transform.vert_slide` dans contexte édition (wire 1 ou 2), sélection et destinations connues. Dans les deux rails différents 2 et 4, départs coïncidents, la tie projection conserve le premier sommet index0 comme actif ; le banc vérifie une distance commune 0,8, indépendamment de la longueur propre de l'autre rail.

| Cas | Statut | Erreur coordonnée max |
|---|---|---:|
| quarter | NUMERICAL_MATCH | 0 |
| negative clamp | NUMERICAL_MATCH | 0 |
| unclamped_negative | NUMERICAL_MATCH | 2,38418579e-8 |
| clamped_over | NUMERICAL_MATCH | 0 |
| even | NUMERICAL_MATCH | 1,19209289e-8 |
| even_flipped | NUMERICAL_MATCH | 4,76837159e-8 |
| multi_even | NUMERICAL_MATCH | 1,19209289e-8 |
| multi_flip | NUMERICAL_MATCH | 4,76837159e-8 |
| multi_proportion | NUMERICAL_MATCH | 2,38418578e-8 |

`mapping/codex_w2_geometry_vert_slide.json`, 9/9. Aucun seuil assoupli. Encore distinct du choix de rails/active index par curseur, snappings et modalités de préparation de sélection. Les quatre edge_slide du R5 restent valides ; l'entrée globale modal.slide PARTIAL conserve cette distinction. Nouvelle signature remise A6 pour exposer le stage où contexte explicite est établi.

## A1 post-W251 — volume du tore et grille périodique

La relecture sur le maillage Blender 5.2.2 LTS (d13f752e3b9c), 48 × 16, graine 0, cible 240, confirme les trois normales opposées de production et le compromis de l’essai d’orientation. Une simple homothétie de cet essai échoue à la garde native (RC 1, rapport archivé dans mapping/codex_w2_geometry_quad_volume_rejected.json). Le candidat suivant vérifie la connectivité périodique ordonnée de chaque face, choisit une factorisation de la cible d’après les longueurs des cycles, interpole la grille bilinéairement, puis corrige le volume autour du centroïde sous la garde native existante. Aucune valeur de sortie Blender ne sert au calcul.

| Mesure Blender | Production | Orientation | Grille corrigée |
|---|---:|---:|---:|
| Quads | 240 | 240 | 240 |
| Normales opposées estimées | 3 | 0 | 0 |
| Écart absolu de volume à la source | 0,100387 | 0,108632 | 0,000000129 |
| Aspect P95 | 6,60361 | 6,60361 | 1,83376 |
| Distance échantillonnée vers la source | 0,16502 | 0,14678 | 0,06053 |
| Distance échantillonnée depuis la source | 0,12282 | 0,10346 | 0,06468 |

Un cas QUALITY_COMPARISON, douze critères satisfaits. Le volume est comparé à la source. QuadriFlow produit 243 faces. quad.torus reste PARTIAL car le chemin est isolé dans crates/aether_geometry/examples/codex_w2_quad_volume.rs. La production demeure inchangée. À valider avant intégration sur d’autres grilles, maillages réindexés et attributs.

Compilation directe rustc --edition 2021 RC 0 avec les rlib existantes aether_geometry et serde_json et les dossiers de dépendances de target/codex_w2_geometry/debug/build/*/*/out. Aucun cargo test A1 à ce point. python tests/differential/verify_codex_w2_geometry_quad_volume.py RC 0, résultat et empreintes des trois exécutables dans mapping/codex_w2_geometry_quad_volume.json. Le script utilise les exemples déjà construits dans target/codex_w2_geometry/debug/examples.
Compilation complémentaire Cargo --profile test --locked --offline de codex_w2_quad_volume dans target/codex_w2_rigs RC0. Les mesures précédentes portent sur le binaire rustc isolé.

## A1 post-W251 — sculpture des couleurs de points

Le module aether_sculpt::color_w2 exporte color_stroke et ColorBrush. Il traite un groupe de points visibles FLOAT_COLOR à rayon constant, masque individuel, pression pleine, sans symétrie ni texture. PAINT compose la couverture de chaque touche sur la couleur initiale en mode MIX sec. BLUR interpole la moyenne des voisins de chaque sommet. SMEAR PINCH projette les directions dans le plan tangent et cumule les poids des chemins de deux arêtes. Les lectures utilisent le tampon précédent. Les chemins de PAINT et BLUR ignorent la première touche, contrairement à SMEAR.

Le banc active les assets Essentials Paint Hard, Blur et Smear dans le contexte SCULPT avec pile undo et vue de dessus. Une grille de 16 points reçoit un masque variant de 0 à 1. Les couleurs unifiées sont désactivées pour que la valeur rouge du pinceau soit bien la couleur active. Chaque cas contrôle les 64 composantes RGBA, la modification effective de la couche, le type et les retours FINISHED. Seuls les paramètres et le maillage initial sont fournis au pilote Rust.

| Type | 2 touches à 0,5 | 3 touches à 0,8 | 2 touches à 1 | Écart max |
|---|---|---|---|---|
| PAINT | EXACT | EXACT | EXACT | 0 |
| BLUR | NUMERICAL | EXACT | NUMERICAL | 5,96046448e-8 |
| SMEAR | EXACT | EXACT | EXACT | 0 |

Blender 5.2.2 d13f752e3b9c, 9/9 avec seuil 1e-6, RC 0. Rapport mapping/codex_w2_geometry_color.json. Les trois entrées passent de UNTESTED à PARTIAL. Les attributs CORNER, BYTE_COLOR, autres mélanges et déformations, textures, pression variable, gestes de rayon partiel, limites PBVH et routage interactif restent à couvrir. Le module W260 a été laissé intact.

Commandes de reproduction PowerShell depuis la racine, avec le cache isolé existant. Les quatre tests color_w2 sont distincts du dernier replay Cargo historique de 63 tests. Compilation des deux exécutables, tests 4/4 et différentiel RC 0.

~~~powershell
rustc --edition 2021 --test crates/aether_sculpt/src/color_w2.rs -o target/codex_w2_geometry/color_test.exe
& target/codex_w2_geometry/color_test.exe
$build='target/codex_w2_geometry/debug/build'
$deps=@(Get-ChildItem "$build/*/*/out" -Directory | ForEach-Object {"-Ldependency=$($_.FullName)"})
$json=Get-ChildItem "$build/serde_json/*/out/*rlib"
rustc --edition 2021 tests/differential/codex_w2_color.rs @deps --extern "serde_json=$($json.FullName)" -o target/codex_w2_geometry/color_native.exe
python tests/differential/verify_codex_w2_geometry_color.py
~~~
