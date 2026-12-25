# Validation Codex du remaillage quad natif

L’opérateur `object.quadriflow_remesh` appelait directement `apply_remesh_voxel`. Le seul changement de routage se trouve dans `crates/aether_mcp/src/ops_wave162.rs`. Il appelle désormais `aether_geometry::quad_remesh` et annonce la méthode `projected_quad_patches`. Le paramètre `target_faces` a priorité. Pour les anciens appels, la cible est l’aire divisée par le carré de `voxel_size`, arrondie et bornée. Aucun volume intermédiaire n’est construit.

## Méthode

Les polygones d’un maillage mixte sont découpés en quadrilatères reliant sommet, milieu d’arête, centre de face et milieu suivant. Les milieux sont partagés. Pour une entrée entièrement quadrangulaire, le solveur groupe les arêtes opposées en bandes. Il recherche des nombres entiers de subdivisions par bande en pénalisant l’allongement et l’écart au nombre demandé. L’interpolation bilinéaire réutilise les sommets communs selon l’orientation canonique de l’arête.

La relaxation de Jacobi déplace chaque sommet mobile de 40 % vers le barycentre de ses voisins et le reprojette sur la surface d’entrée avec le BVH. Les bords et les plis de plus de 45° sont fixes par défaut. Une itération qui retournerait un coin est écartée. La limite est de 250 000 faces, un million de sommets et 32 itérations, avec cinq par défaut.

Le solveur conserve la structure des plaques de base. Il ne fait ni décimation globale, ni optimisation du champ d’orientation de QuadriFlow. Le nombre de faces demandé reste indicatif. Une entrée dense peut donc produire davantage de faces que demandé. Les faces concaves, les indices invalides, les arêtes à plus de deux faces et les orientations incohérentes peuvent conduire à un refus explicite. Il n’y a pas de contrainte de symétrie imposée. Les indices et emplacements de matériaux ainsi que le lissage par face sont conservés. UV, poids, couleurs et clés de forme ne sont pas reprojetés.

## Mesures

Exécuter `python tests/differential/verify_codex_quad_remesh.py`. Un premier processus Blender 5.2.2 LTS crée les entrées et exécute QuadriFlow avec graine 0, préservation des plis et des bords, symétrie désactivée. L’exemple Rust traite les mêmes positions et faces. Un deuxième processus Blender applique le même calcul de métriques aux deux sorties et à la source. Le rapport détaillé est `mapping/codex_quad_remesh_parity_report.json`.

Pour chaque maillage fermé, le contrôle exige que les deux sorties conservent la caractéristique d’Euler, que chaque arête soit partagée par deux faces, que l’aire et le volume soient positifs et que toutes les faces Rust soient des quads. Les valeurs d’aire, de volume, de rapport d’aspect et de distance sont comparatives et ne sont pas des tests d’égalité à QuadriFlow.

Les faces sont triangulées en éventail. Le volume est la valeur absolue de la somme des volumes signés. L’aspect est le rapport entre la plus longue et la plus courte arête du quad. La distance de Hausdorff est une estimation symétrique par recherche du triangle le plus proche aux sommets, milieux des arêtes et centres des triangles. Cette estimation n’est pas une borne supérieure continue.

## Résultats de l’exécution

| Source | Solveur | Faces | Aire | Volume | Aspect moyen | Aspect maximal | Hausdorff estimée vers la source |
|---|---|---:|---:|---:|---:|---:|---:|
| Cube | AETHER | 216 | 24,000000 | 8,000000 | 1,0000 | 1,0000 | 0,000000233 |
| Cube | Blender | 216 | 23,996436 | 7,999465 | 1,0038 | 1,0197 | 0,002141073 |
| Icosphère | AETHER | 960 | 11,615539 | 3,647282 | 1,4384 | 1,7319 | 0,011277365 |
| Icosphère | Blender | 961 | 11,587243 | 3,637486 | 1,1661 | 1,8370 | 0,029244265 |
| Tore | AETHER | 768 | 28,572261 | 6,781822 | 1,9854 | 2,6773 | 0,014602260 |
| Tore | Blender | 774 | 28,358887 | 6,736009 | 1,2417 | 2,2523 | 0,050207235 |

Les trois contrôles topologiques passent. Les six sorties ont zéro arête non-manifold. Les distances symétriques estimées entre AETHER et Blender valent respectivement 0,002141073, 0,029342370 et 0,044133589. Le tore montre la principale limite de la grille de bandes, avec des quads plus allongés. Les cibles 216, 960 et 768 sont atteintes sur ces trois cas, sans garantie générale.

Le test de routage `cargo test -p aether_mcp --lib wave162_scene_node_and_workspace_ops_work --target-dir target/codex_verify --quiet` passe, avec un test exécuté et 23 filtrés. Les trois tests unitaires propres au solveur couvrent le partage des arêtes du cube, le bord d’un triangle et le rejet d’entrées invalides.
