# VALIDATION_WAVE119

## Objectif
1. Corriger la topologie des **cellules ambiguës (selle diagonale)** dans `surface_nets` (`crates/aether_geometry/src/isurface.rs`) via séparation manifold par composantes connexes des coins positifs (élimination des arêtes *bowtie* non-manifold).
2. Vérifier la **collision élastique sphère-sphère à deux corps** (`step_rigid_world_ccd`) et le **frottement de glissement de Coulomb** (`mu * g * t`).

## Fichiers modifiés / créés
- `crates/aether_geometry/src/isurface.rs` (cellules ambiguës : 8 slots de sommet par cellule + union-find des coins positifs sur les 12 arêtes du cube)
- `crates/aether_physics/examples/wave119.rs` (nouveau)
- `tests/differential/verify_wave119.py` (nouveau)
- `mapping/wave119_parity_report.json` (nouveau)

## Résultats (`python tests/differential/verify_wave119.py` — **3/3 PASS**, `EXIT=0`)
- `surface_nets_ambiguous_diagonal_cell_volume_and_topology` : deux voxels diagonaux `(1,1,1)` et `(2,2,1)` — avant correction : `14` sommets, `12` faces, **`non_manifold = 1`** (arête bowtie). Après correction : **`16` sommets, `12` faces, `non_manifold = 0`**, volume signé **`0.074074`** = valeur analytique exacte `2/27`. Référence Blender 5.2.2 LTS Geometry Nodes `PointsToVolume → VolumeToMesh` exécutée (`544` sommets, `540` faces).
- `rigid_two_body_elastic_collision_momentum_and_velocity` : `mA=1, vA=+3`, `mB=2, vB=-1`, `e=1` → AETHER `va = -2.333333`, `vb = +1.666667`, erreur de quantité de mouvement **`0.0`** (théorie analytique exacte `-7/3`, `+5/3`). *Note honnête* : la sonde headless Bullet `kinematic=False` de Blender a retourné `(0.0, 0.0)` car la transition d'impulsion cinématique n'a pas été injectée en mode headless.
- `rigid_coulomb_sliding_friction_deceleration` : `v0=4.0, mu=0.5, e=0.0, t=0.5 s` → AETHER `vx = 1.547500` vs théorie `1.547500` (**erreur `0.0`**).

## Tests unitaires
- `cargo test -p aether_geometry --quiet` : **11/11 PASS** (`0` erreur, `0` avertissement).
