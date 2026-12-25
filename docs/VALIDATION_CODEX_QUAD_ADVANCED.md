# Quad remesh avancé : solveur natif AETHER, pas une copie de QuadriFlow

Référence : Blender 5.2.2 LTS, source `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`. Fichiers étudiés : `source/blender/editors/object/object_remesh.cc` (cibles, symétrie, validations), `intern/quadriflow/quadriflow_capi.cpp`, `extern/quadriflow/src/main.cpp`, `field-math.hpp`, optimiseur, singularités et extraction de la carte entière. Le benchmark appelle réellement `bpy.ops.object.quadriflow_remesh` ; le solveur natif n’appelle aucun exécutable ni service. Le résultat est une **comparaison de qualité**, pas une preuve d’identité des sommets ou des quads.

## Algorithme et garanties

* Si la base de plaques atteint la cible, le solveur subdivise. Au-delà du budget demandé, il triangule puis applique des contractions d’arêtes Garland–Heckbert avec quadriques de plan pondérées par l’aire. Le minimum 3×3 est testé avec les extrémités et le milieu ; repli sur candidats bornés en cas de singularité. Contractions par lots déterministes, anneaux indépendants ; lien commun conforme aux faces incidentes, interdiction de dupliquer un triangle, de retourner la normale locale, de contracter un étranglement de frontière ou de supprimer la dernière face d’une composante. Préservation stricte des sommets de bord si demandée et protection des plis et interfaces de matériau. Si la dernière série n’a aucune contraction valide, on retourne la résolution faisable, pas un nombre inventé.
* Un polygone concave simple est découpé par oreilles orientées, avec remappage des données FACE/CORNER et UV. Les auto-intersections et dégénérescences sans oreille positive ne sont pas un format d’entrée supporté.
* Champ 4-RoSy au centre des faces : estimation locale du tenseur de courbure à partir de la variation des normales ; directions principales pondérées par l’anisotropie. Transport entre repères par la tangente de la charnière commune. Conditions d’attache sur le contour et les plis. Résolution globale du laplacien de connexion complexe par gradients conjugués préconditionnés, puis Jacobi à norme unitaire. Indices de défaut par enroulement autour des sommets intérieurs ; l’advection est amortie aux défauts. La connectivité finale reste celle de plaques ; **pas** d’optimisation de singularités entières ou d’extraction du flot global de QuadriFlow.
* Cibles explicites, ratio des polygones d’origine ou aire / longueur². Les bandes opposées partagent leur fréquence ; allocation selon longueur et courbure, puis recherche discrète des incréments entiers pour améliorer les cibles non divisibles. Une bande fermée ou une frontière protégée peut rendre un nombre impossible. Pas de promesse de budget exact. Si la base dépasse significativement la cible, le solveur essaie aussi des paires convexes de triangles de même matériau : appariement maximum sur le graphe dual à fleurs impaires, initialisé par coût d’angle/aspect. Seul un appariement **parfait** renvoie directement un maillage tout-quad ; une recherche plafonnée ou une composante de parité incompatible garde la méthode des plaques.
* Symétrie XYZ optionnelle : coupe du demi-espace positif, contrainte de bord immobile pendant la relaxation, réflexion de la moitié/octant et soudure par identité des sommets du plan. Pas d’appariement arbitraire par proximité. Les faces strictement coplanaires avec le miroir ne sont pas dupliquées et un demi-espace vide est refusé. Sur une entrée asymétrique la symétrisation change intentionnellement l’autre côté.
* Relaxation tangentielle guidée par champ et reprojection BVH. Validation orientée des quatre coins à chaque itération ; essais à pas décroissants. Sur la relaxation, la dégradation supplémentaire d’aire et, si fermé, de volume signé absolu est bornée à 0,25 % de la mesure source relativement au maillage après projection. Ce n’est **pas** une contrainte exacte des quantités ni une preuve contre les auto-intersections non locales.
* Attributs : plusieurs UV par coin (échantillonnage du côté intérieur à la face pour distinguer les coutures), couleurs POINT RGBA, poids des groupes, déplacements relatifs des shape keys, matériaux et smooth par face. Attributs numériques POINT/FACE/CORNER par barycentres ; discrets par sommet de poids maximal. Le domaine EDGE suit la règle de `mesh_remesh_voxel.cc::find_nearest_edges` : face source la plus proche du milieu de l’arête de sortie, puis milieu d’arête **réelle du polygone** le plus proche. Les données mal dimensionnées, les domaines inconnus et le transfert EDGE sur un n-gone concave qui doit être prédécoupé sont refusés explicitement, plutôt que d’inventer une valeur pour sa nouvelle diagonale. Les groupes sont interpolés sans imposer de normalisation si les poids source ne somment pas à un. Pas d’identification d’un squelette ou de transfert de contraintes sur ses os.

## Reproduire

Après le bootstrap PowerShell du propriétaire : `cargo test --offline --target-dir target/codex_quad -p aether_geometry --lib --test codex_quad_advanced` et `python tests/differential/verify_codex_quad_advanced.py`. Le pilote utilise un répertoire temporaire sous `tests/` et vérifie version et hash à chaque Blender headless. Pour la route MCP exposée, voir le rapport d’intégration du coordinateur : aucune modification des fichiers de routage par l’agent 1.

Chaque fixture est produite **avant** les deux solveurs ; AETHER ne lit que les données d’entrée. Chaque résultat est mesuré par le même programme indépendant dans Blender. Distances bidirectionnelles : vertices, milieux des arêtes, centres de polygones/triangles vers le BVH de triangles, pas de borne supérieure continue. Filtre de normale inversée : désaccord de normale avec la face source la plus proche ; voisinage ambigu sur des surfaces très rapprochées. Mesures des faces, composantes, Euler, incidences, aspect moyen/max/P95 et temps. Le nombre d’arêtes de bord est distingué des arêtes d’incidence >2 ; le volume d’une surface ouverte n’a pas valeur de volume physique. Les écarts absolus et relatifs sont ventilés **par métrique** (unités différentes). Un dénominateur nul donne null sauf égalité exacte.

## État de validation

Exécution et bilan machine : `mapping/codex_quad_advanced_parity_report.json`. Ce document n’annonce aucune parité globale. Les tests de transfert analytique visent le contrat natif ; des maillages remeshés par des méthodes différentes n’ont pas de correspondance d’indices. Les douze comparaisons portent sur des tailles de laboratoire ; une mesure sur ces fixtures n’est pas un SLA de production. La mémoire rapportée est le pic d’ensemble résident du processus natif par fixture ; pour Blender, le pic du processus partagé depuis son démarrage. Il ne faut pas soustraire l’un de l’autre comme s’il s’agissait d’une mesure de l’allocateur.

Contrôles natifs ciblés exécutés : 15 tests historiques de la bibliothèque et 6 nouveaux tests indépendants (champ tangent de norme unitaire ; maillage ouvert décimé avec bord et orientation préservés ; réflexion des trois axes et Euler fermé ; deux canaux UV avec couture, couleur, groupe, shape key et attribut ; polygone concave, cibles et entrées refusées). Le bilan du dernier passage et les limitations observées sont consignés ci-dessous.

### Divergences qui ont déclenché des corrections

1. La première passe sur 12 fixtures a réduit l’icosphère dense de 1 280 triangles à 252 quads (référence 264 pour cible 256), mais le tore, le cylindre et Suzanne dépassaient la cible. Reconstituer les plis après chaque lot QEM rigidifiait des plis artificiels engendrés par la simplification. Le graphe des plis géométriques et des interfaces est désormais construit sur la surface source puis propagé par les contractions. Les branches et coudes restent ancrés ; les chaînes souples peuvent être simplifiées le long de leur segment. Une extraction par appariement tout-quad est également tentée quand les plaques dépassent le budget.
2. Le cas XYZ asymétrique échouait initialement sur un petit triangle de coupe ; une nouvelle mesure détectait ensuite une arête de champ non-manifold après réflexion. Les coordonnées proches du plan sont stabilisées avant la coupe à la précision positionnelle relative d’une source float32. Surtout, seules les arêtes de bord réelles dans le plan permettent désormais une soudure ; les anneaux intérieurs ne sont pas assimilés à la frontière parce que leur coordonnée est nulle. La contraction à travers la frontière est interdite sur le demi-maillage. Aucun seuil de comparaison n’a été élargi.

### Résultat mesuré R2 (avant éventuelle R3)

21/21 tests Rust. Le banc différentiel a produit **6 QUALITY_COMPARISON, 6 PARTIAL, 0 FAILED**. PARTIAL ne compte pas comme un succès de parité.

| Fixture | Source | Cible | AETHER | Blender | Statut | Motif si partiel |
|---|---:|---:|---:|---:|---|---|
| cube | 6 | 96 | 96 | 96 | QUALITY_COMPARISON | aucun |
| icosphere | 320 | 180 | 180 | 186 | QUALITY_COMPARISON | aucun |
| uv_sphere | 512 | 249 | 246 | 212 | PARTIAL | reference: more than 10% from requested face count |
| torus | 768 | 240 | 240 | 243 | PARTIAL | rust: opposing nearest-source normals |
| suzanne | 500 | 450 | 1734 | 413 | PARTIAL | rust: opposing nearest-source normals; rust: more than 10% from requested face count; reference: opposing nearest-source normals |
| cylinder | 42 | 221 | 222 | 229 | QUALITY_COMPARISON | aucun |
| open_grid | 238 | 175 | 186 | 169 | QUALITY_COMPARISON | aucun |
| concave | 1 | 96 | 96 | 80 | PARTIAL | reference: more than 10% from requested face count |
| dense_ico | 1280 | 256 | 252 | 264 | QUALITY_COMPARISON | aucun |
| two_components | 640 | 186 | 186 | 196 | QUALITY_COMPARISON | aucun |
| asymmetric_xyz | 320 | 255 | 600 | 288 | PARTIAL | rust: more than 10% from requested face count; reference: Euler; reference: components; reference: opposing nearest-source normals; reference: more than 10% from requested face count |
| uv_weights | 238 | 121 | 186 | 121 | PARTIAL | rust: more than 10% from requested face count |

Sur cette exécution Windows, le remesh Rust (hors lancement et sérialisation) a pris de 0,004 à 0,303 s par cas. Le pic résident natif observé est de 6,5 à 9,3 Mio ; il comprend le processus. Blender exécute les 12 fixtures dans un processus partagé. Le temps global de cette exécution avec --hold-link inclut la file d’attente du linker : utiliser les durées par solveur, pas ce temps global, pour la comparaison.

### Révision sélectionnée : R3, expérience appariée R2/R3

L’exécutable R2 a tourné **avant** de construire R3. Pour chaque fixture, AETHER R2 et R3 utilisent les mêmes sommets, les mêmes polygones et exactement la même sortie Blender de référence. Blender peut produire des comptes légèrement variables entre exécutions malgré la graine 0 ; cela ne change donc pas le bilan A/B. 22/22 tests Rust (16 dans la bibliothèque, dont la transition locale, plus 6 tests d’intégration). 12 comparaisons réelles : **6 QUALITY_COMPARISON, 6 PARTIAL, 0 FAILED**.

Les paires de triangles utilisables sont maintenant conservées même sans appariement parfait. Les faces à nombre impair de côtés sont reliées dans le graphe dual ou au contour ; les chemins indiquent exactement les arêtes à partager. Les quads hors du voisinage ne sont pas subdivisés. Les polygones de transition utilisent des oreilles quadrangulaires convexes ou une couronne intérieure si un milieu de bord est colinéaire. Un test local exige qu’une rangée de quads reste intacte, que l’aire, Euler et l’orientation soient conservées.

| Fixture | Cible | AETHER R2 → R3 | Blender apparié | Normales opposées R2 → R3 | Hausdorff max* R2 → R3 | Aspect P95 R2 → R3 | Statut |
|---|---:|---:|---:|---:|---:|---:|---|
| cube | 96 | 96 → 96 | 96 | 0 → 0 | 1.1921e-07 → 1.1921e-07 | 1 → 1 | QUALITY_COMPARISON |
| icosphere | 180 | 180 → 180 | 186 | 0 → 0 | 0.070204 → 0.070204 | 2.99 → 2.99 | QUALITY_COMPARISON |
| uv_sphere | 249 | 246 → 246 | 203 | 0 → 0 | 0.034454 → 0.034454 | 2.97 → 2.97 | PARTIAL |
| torus | 240 | 240 → 240 | 243 | 3 → 3 | 0.16502 → 0.16502 | 6.6 → 6.6 | PARTIAL |
| suzanne | 450 | 1734 → 712 | 413 | 32 → 0 | 0.25325 → 0.028263 | 6.46 → 9.95 | PARTIAL |
| cylinder | 221 | 222 → 222 | 229 | 0 → 0 | 0.030597 → 0.030597 | 9.85 → 9.85 | QUALITY_COMPARISON |
| open_grid | 175 | 186 → 186 | 169 | 0 → 0 | 2.0319e-06 → 2.0319e-06 | 8.07 → 8.07 | QUALITY_COMPARISON |
| concave | 96 | 96 → 96 | 80 | 0 → 0 | 2.0915e-07 → 2.0915e-07 | 3.05 → 3.05 | PARTIAL |
| dense_ico | 256 | 252 → 252 | 264 | 0 → 0 | 0.0328 → 0.0328 | 3.06 → 3.06 | QUALITY_COMPARISON |
| two_components | 186 | 186 → 186 | 196 | 0 → 0 | 0.10801 → 0.10801 | 3.11 → 3.11 | QUALITY_COMPARISON |
| asymmetric_xyz | 255 | 600 → 248 | 288 | 0 → 0 | 0.12869 → 0.13687 | 14.4 → 6.01 | PARTIAL |
| uv_weights | 121 | 186 → 186 | 121 | 0 → 0 | 2.0319e-06 → 2.0319e-06 | 8.07 → 8.07 | PARTIAL |

*Maximum des deux directions **échantillonnées** entre sortie et source, pas une borne continue.

**Compromis retenus :** Suzanne conserve ses composantes, passe de 1 734 à 712 quads pour 450, de 32 à 0 normales opposées et de 0,253 à 0,0283 en distance ; le rapport d’aspect au percentile 95 se dégrade de 6,46 à 9,95. La forme XYZ passe de 600 à 248 pour 255, toujours exactement symétrique dans les trois axes ; la distance augmente de 0,1287 à 0,1369, et les écarts absolus d’aire et de volume augmentent respectivement de 0,358 à 0,563 et de 0,251 à 0,306. Les dix autres résultats gardent leurs mesures géométriques. UV+poids reste à 186 pour 121 et le tore garde trois désaccords de normales. Aucun de ces points ne reçoit un statut de parité.

**Traçabilité :** SHA256 binaire R2 `6022a37c1508f4f3cfadbf7ab169079e64e4bdfb26d5d5415dd144b1fd30903b`, R3 `29bfd61ac10e2f50ae368e66115c58651891d4a0d38a12356050ab0bee7f7ab4`. L’objet `revision_evidence` dans le JSON préserve la première passe R2 et les écarts appariés par cas. Pour comparer une révision suivante, utiliser `--compare-existing` **avant** de reconstruire son exemple.
