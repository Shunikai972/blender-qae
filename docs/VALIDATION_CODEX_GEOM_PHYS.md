# AETHER – Bloc B, validation partielle

Blender 5.2.2 LTS, d13f752e3b9c. Cible Cargo exclusive `target/codex_geom_phys`. Aucun paquet externe ajouté.

## Fichiers et comportement

- `crates/aether_bmesh/src/edit.rs` et `crates/aether_bmesh/examples/codex_rails.rs` — `grid_fill_rails` développe les chaînes opposées inégales avec le parcours de `BM_edgeloop_expand` et représente les divisions à distance nulle par leurs indices déjà fusionnés. Les quads réduits deviennent des triangles. Le test compare la connectivité d'un pentagone filaire, sans ordre des faces ni enroulement.
- `crates/aether_sculpt/src/lib.rs` — Clay Strips partage le calcul du dab, y compris base orientée, masque, atténuation en profondeur et arrondi. Le dispatch déduit le plan des sommets proches et prend un décalage et un arrondi de 0,15, une échelle de 1 et aucun trim. `apply_radial_stroke` tourne le centre et la direction autour d'un axe local et applique les dabs successivement.
- `crates/aether_volumes/src/lib.rs`, `crates/aether_volumes/src/grid.rs`, `crates/aether_volumes/examples/codex_grid.rs` — Surface Nets visite uniquement les coins bas actifs et ignore les cellules incomplètes. `aether_volumes::grid::{ScalarGrid, VectorGrid, Boolean}` utilise des indices signés, un pas isotrope et une origine mondiale. Les champs offrent get, sample trilinéaire, map, world, laplacian et advect RK2 à topologie fixe. Les scalaires exposent gradient, offset et boolean avec raccord polynomial optionnel. Les vecteurs exposent curl et divergence. Les grilles booléennes doivent partager la même transformation. Le raccord ne réinitialise pas les distances et ne reproduit pas SDF Grid Fillet. Les valeurs inactives utilisent un fond uniforme, les intérieurs négatifs doivent être fournis explicitement.
- `crates/aether_physics/src/lib.rs`, `crates/aether_physics/src/implicit.rs`, `crates/aether_physics/examples/codex_cg.rs` — nouvelle voie `implicit::Step::solve` sur ClothSimulation, vitesses explicites en entrée/sortie et forces externes. Résolution CG projetée sur sommets libres, résidu relatif 1e-9, opérateur M − h Jv − h² Jx. Le solveur borne les valeurs propres transversales négatives en compression, utilise des ressorts de distance pour les diagonales et la flexion et applique ensuite la correction spatiale existante pour les auto-collisions de sommets. `implicit::pressure` reçoit le rapport volumique et la pression uniforme déjà corrigée par Boyle. Il intègre le gradient hydrostatique après retrait de la moyenne surfacique, ignore les triangles avec un poids nul et pondère les forces par sommet. Pour les n-gones, triangulation en éventail. Le calcul du volume pondéré reste à la charge de l'appelant.

## Reproduction et portée

```powershell
cargo test --offline --target-dir target/codex_geom_phys -p aether_bmesh -p aether_sculpt -p aether_volumes -p aether_physics -p aether_geometry --lib --quiet -j 2
python tests/differential/verify_codex_geom_phys.py
```

Le script écrit `mapping/codex_geom_phys_parity_report.json` et renvoie un code non nul à tout écart hors seuil. Les trois images GN comparent la valeur SDF, les trois dérivées et le laplacien au voxel (8,0,0), sur une sphère de rayon variable. Le côté Rust initialise analytiquement le voisinage en unités de voxel avec une bande de ±1 comme dans `geometry/intern/points_to_volume.cc`. Le seuil 1e-4 tient compte des soustractions de distances float32 suivies du facteur 1/h² = 16. Connectivité exacte. Pour le tissu, seuil 1e-5 sur 6 images, 5 sous-pas par image, pour surveiller les erreurs accumulées en simple précision. Les pressions sont comparées sur chaque image, contrairement au seul delta final positif cité en W279.

## Limites

Aucune parité revendiquée sur les jonctions de bevel, les UV, le booléen BMesh exact, les autres opérations de découpe, Boundary/Pose, PBVH, automasking, Dyntopo, Multires, corps rigides ou ambiguïtés Surface Nets. Le solveur ne reproduit pas la flexion angulaire ni la loi de compression de Blender. Les autres opérateurs de grille et la sculpture restent à valider en différentiel. Aucun branchement dans les nœuds de Gemini.
