# AETHER : reprise du bloc B (géométrie et physique)

Référence locale réelle : Blender **5.2.2 LTS**, build **d13f752e3b9c**. Les opérateurs Blender tournent dans un processus neuf, en mode `--background --factory-startup`. Rust n'appelle pas Blender pendant la simulation. Les fichiers de la première passe, son script et ses deux échecs restent conservés.

## Surface Nets

`aether_volumes::SparseSdfGrid::extract_surface_nets` construit un sommet par boucle de contour de chaque cellule active. Un test bilinéaire ordonné de façon identique sur les deux cellules règle les selles d'une face ; les coins ambigus ne sont plus fusionnés arbitrairement. Les arêtes qui croisent l'isovaleur sur la première tranche axiale ne disparaissent plus. Les cellules qui n'ont pas huit valeurs finies ne génèrent pas de caps inventés.

Le Rust et Blender construisent séparément les mêmes petites sphères (pas de 0,125 m), deux configurations déconnectées adverses puis une union chevauchante. Comparaison exacte des composantes, caractéristique d'Euler, incidence fermée et sommets isolés ; distance de Hausdorff symétrique sur **sommets** (pas sur surfaces continues), seuil fixé avant mesure à un voxel. L'algorithme n'est pas le polygoniseur OpenVDB et ne règle pas toutes les ambiguïtés trilineaires intérieures.

## Tissu : écart historique et correction

Le rapport d'origine gardait le seuil de volume à 10⁻⁵ m³ et ne le passait ni en pression +3 (0,12666806549 m³ au pire), ni en pression −3 (2,0640564334 m³). La voie générique utilisait des ressorts de longueur pour la flexion et imposait la même réponse en tension et en compression. La numérotation de la géométrie et le choix de diagonales du cube appelé en dur n'étaient pas contractuellement identiques aux entrées de Blender.

La nouvelle API Rust est `aether_physics::implicit::blender_laws::BlenderSprings::{from_mesh,step}`. Elle installe des canaux de tension et compression structurales (loi et Jacobienne Choi–Ko), du cisaillement actif en tension, les charnières angulaires aux arêtes communes et aux diagonales, ainsi que l'amortissement par les vitesses des centres de panneaux. Les termes angulaires sont des forces explicites ajoutées au système linéarisé, comme dans la source de référence. Le solveur générique précédent reste disponible.

Le test exporte uniquement la géométrie **au repos**, y compris les triangles de pression, et les coefficients de Blender vers l'exécutable Rust. Il n'y transmet **aucune** position des images simulées. Les huit trajectoires sont comparées en coordonnées objet (transformée identité, donc également monde). La mesure de volume des quads déformés et non plans doit suivre leur tessellation BMesh, pas une triangulation en éventail autour de l'indice zéro. Changer cette convention après coup produirait un biais même sur des positions identiques.

La source `implicit_blender.cc::cg_filtered` impose une norme résiduelle relative interne de 0,01. C'est une partie de l'intégrateur à reproduire, pas la marge de validation. Une ablation garde les mêmes ressorts et le même maillage, mais restaure le solveur générique plus strict (résidu 10⁻⁹). Le test externe principal et le second maillage exigent tous deux **10⁻⁵ m par sommet et 10⁻⁵ m³ par volume**, sans relaxation après mesure.


## Résultats effectivement mesurés

| Extraction (image) | Rust V/F | Blender V/F | Composantes | χ | Hausdorff sommets (m) | Verdict |
|---|---:|---:|---:|---:|---:|---|
| 1 | 16 / 12 | 16 / 12 | 2 | 4 | 0.0231971098 | PASS |
| 2 | 16 / 12 | 16 / 12 | 2 | 4 | 0.0231971098 | PASS |
| 3 | 142 / 140 | 142 / 140 | 1 | 2 | 2.53729643e-08 | PASS |

| Épreuve tissu et pression | Max. sommet (m) | Max. volume natif (m³) | Max. contre-mesure BMesh (m³) | Sommet, ablation CG 10⁻⁹ (m) | Verdict |
|---|---:|---:|---:|---:|---|
| Cube historique, +0 | 1.16372974e-06 | 6.45116765e-06 | 6.43730317e-06 | 1.11976317e-06 | PASS |
| Cube historique, +3 | 4.62094042e-07 | 1.70262019e-06 | 2.12008658e-06 | 2.17364281e-05 | PASS |
| Cube historique, -3 | 1.08735183e-06 | 4.07725539e-07 | 8.79615798e-07 | 0.000736100129 | PASS |
| Boîte cisaillée indépendante, +0 | 4.62062657e-07 | 1.96798682e-06 | 1.96798682e-06 | 4.62062657e-07 | PASS |
| Boîte cisaillée indépendante, +3 | 2.53888219e-07 | 2.80196178e-07 | 2.72471564e-07 | 0.000378090907 | PASS |
| Boîte cisaillée indépendante, -3 | 3.88427863e-07 | 2.66190205e-07 | 3.13159195e-07 | 0.00249909676 | PASS |

Tests unitaires sur les cinq bibliothèques : 67 réussis, 0 échec. Avertissements Cargo dans les trois comparateurs et la suite : 0.

## Reproduire sur la cible exclusive

```powershell
cargo test --locked --offline -j 1 --target-dir target/codex_geom_phys -p aether_bmesh -p aether_sculpt -p aether_physics -p aether_geometry -p aether_volumes --lib
python tests/differential/verify_codex_surface_nets.py
python tests/differential/verify_codex_cloth_angular.py
python tests/differential/verify_codex_cloth_angular_holdout.py
```

## Ce qui n’est pas validé

La boîte de contrôle change la géométrie au repos (échelles anisotropes et cisaillement), la raideur et l’amortissement, le nombre de sous-pas (4 au lieu de 5) et l’échelle de temps (0,55 au lieu de 1). Deux maillages fermés sans obstacle ne couvrent pas les collisions, les groupes de sommets, les coutures, les tissus ouverts ni tous les comportements angulaires. La mesure native de volume est bornée aux triangles et quads de projection strictement convexe. Le solveur générique précédent et son rapport historique ne sont pas déclarés rétrospectivement réussis.

Bevel ARC/PATCH, UV, booléens BMesh exacts, sculpture PBVH/automasking, Dyntopo/Multires avancés et parité des corps rigides ne sont pas clos. Cette reprise n’ouvre pas d’éditeur et ne modifie aucun routeur de nœuds de Gemini. Aucun changement de dépendance. Pour les preuves antérieures des autres opérateurs, voir le rapport initial ; elles ne sont pas recomptées dans les nouveaux cas.

Les résultats numériques détaillés, paramètres, positions par image et empreintes des données sources figurent dans les JSON sous mapping/.
