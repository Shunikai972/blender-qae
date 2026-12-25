# Validation Codex des Geometry Nodes

Référence Blender 5.2.2 LTS, d13f752e3b9c. Depuis la racine AETHER, après le bootstrap PowerShell, exécuter `python tests/differential/verify_codex_nodes.py`. Le pilote ouvre un graphe par expérience avec les réglages d’usine, puis exécute l’exemple Rust `codex_nodes` dans `target/codex_verify`. Les fichiers temporaires restent sous `tests`.

Le rapport `mapping/codex_nodes_parity_report.json` donne un écart absolu maximal par expérience. Le seuil est de 10⁻⁶. Un nombre différent de valeurs, une sortie absente ou une différence de topologie font échouer la comparaison. Les identifiants sont réordonnés selon les positions, puis les valeurs originales sont comparées sans arrondi. Le tri interne des indices de chaque face ignore son orientation. Les points sont convertis en sommets pour la lecture dans Blender.

| Expérience | Sorties réellement comparées |
|---|---|
| Proximity, Sample Nearest Surface, Raycast | Surface rectangulaire, position source liée à (0,75, 0,25, 2). Position la plus proche, distance, validité, échantillonnage de Position, intersection, normale et distance du rayon |
| Attribute Statistic | Les huit sorties scalaires sur les quatre poids 1, −2, 4 et 8 |
| Capture Attribute | Index des sommets capturé, puis matérialisé par Store Named Attribute |
| Separate Geometry et Join Geometry | Masque booléen par sommet, sortie inversée avec arête libre, puis jonction de deux plans décalés |
| Mesh to Curve, Curve to Mesh, Curve to Points | Chaîne ouverte de trois points, nombre de splines, balayage circulaire à quatre côtés et échantillonnage évalué |
| Distribute Points on Faces | Positions sur deux triangles, mode Random, densité 4,5 et graine 7 |
| Distribute Points in Volume | Volume Cube 3 × 3 × 3, densité 1, mode Grid et pas unitaire |
| Mesh Boolean, Subdivision Surface, Triangulate | Intersection de cubes avec solveur Exact côté Blender, niveau 1 sans surface limite, diagonale Fixed |
| Repeat, Simulation, Foreach Geometry Element | Trois translations, trois images à 24 Hz, génération d’un point par élément. Chaque zone est testée comme une paire, sans statut individuel attribué à ses deux bornes |
| Bézier et NURBS | Échantillons d’une Bézier à poignées libres et d’une NURBS quadratique ouverte à poids 1, 2, 1, résolution 6 |

Les corrections portent notamment sur les noms des entrées Blender, les sorties multiples, la sélection par masque, les arêtes libres, les champs de points, le découpage en chaînes et la suppression de la connectivité d’origine sur la sortie générée du Foreach. Les tirages de surface utilisent la graine par triangle et l’arrondi probabiliste de Blender. Le test d’instanciation du catalogue attend désormais 240 points × 6 faces sur le cube de surface 24 à densité 10. Les distributions sont bornées à un million de points. Les garde-fous du graphe et des zones sont conservés.

Le banc ne couvre pas tous les modes des classes de `mapping/nodes.json`. Restent notamment les champs arbitraires et domaines autres que POINT, la propagation complète des UV et matériaux, les profils libres, Poisson Disk, le volume aléatoire, les booléens dégénérés, les nœuds de zone isolés et les nœuds de courbe à vecteur de nœuds personnalisé. Ces observations ne constituent pas une mesure de couverture du catalogue.
 
## Résultats

Les 20 expériences passent. L’erreur absolue maximale de 3,3996723303175713 × 10⁻⁷ est observée sur la courbe de Bézier. Le graphe utilise une liaison Combine XYZ explicite pour empêcher la substitution implicite du champ Position par Blender. L’essai booléen fixe le solveur Exact sur les faces coplanaires.
