# AETHER — Codex W2 Simulation / Volumes / Alembic & OpenVDB

Référence verrouillée : Blender 5.2.2 LTS, `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`. Toutes les évaluations bpy ont été lancées à partir de processus factory-startup, les bakes Mantaflow sont réellement produits, et la comparaison OpenVDB lit les archives natives avec le binding OpenVDB livré dans Blender. Aucun dépôt upstream ou fichier Gemini n'a été modifié. Les résultats W1 restent dans `VALIDATION_CODEX_ALEMBIC_VDB.md`. Ceci est une couverture partielle, pas la parité générale Blender.

## Reproduction du deuxième tour W2

Depuis la racine AETHER avec bootstrap usuel, deux jobs, cible séparée et sans autres linkers CodeX concomitants :

```powershell
cargo test --profile dev --offline --jobs 2 -p aether_io -p aether_physics -p aether_volumes --target-dir target/codex_w2_volumes --lib --test codex_volumes --test codex_w2_volumes --test codex_w2_mac --test codex_w2_physics --test codex_w2_gas --test codex_w2_liquid_surface --test codex_w2_rigid3d --test codex_w2_manta_cache --test codex_w2_blosc2
cargo build --offline --jobs 2 -p aether_io -p aether_physics -p aether_volumes --target-dir target/codex_w2_volumes --example codex_w2_volumes --example codex_w2_manta_cache --example codex_w2_mantaflow --example codex_w2_physics
python tests/differential/verify_codex_w2_volumes.py --no-build
python tests/differential/verify_codex_w2_mantaflow.py --no-build
python tests/differential/verify_codex_w2_physics.py --no-build
```

Les 80 tests Rust uniques sont passés au second tour (62 anciens dont 5 W1 `codex_volumes`, 18 W2). Le premier lien avait 70 tests verts, déjà inclus. Le second tour a initialement arrêté sur le joint incompatible ci-dessous; le test compatible et les tests volumes restants ont ensuite été exécutés RC0, sans toucher la production du solveur. Les quatre exemples ont effectivement compilé RC0. Le rapport physics Blender date du premier lien, qui avait déjà le CCD sphères, XPBD et les mêmes noyaux du test. Le nouveau rigid3d n'est pas exercé dans ce rapport Blender.

## OpenVDB : 92 assertions, 81 EXACT_MATCH et 11 NUMERICAL_MATCH

`mapping/codex_w2_volumes_vdb_report.json`, SHA-256 `79bc29f8e1ff37dde85955899d2d808afb737ddcaf60386e44562b62b625328f`, RC0, maximum absolu 3,552713678800501e-15, tolérance posée 1e-10. Les 92 sont des assertions, pas 92 fonctionnalités.

- `SparseArchiveGrid::FloatHalf/Vec3sHalf` écrit un descripteur HalfFloat **et** sa métadonnée booléenne obligatoire `is_saved_as_half_float`. La toute première production, suffixe seul, a été refusée à la réouverture officielle (erreur KeyError Map) ; les quatre fichiers copiés et corrigés uniquement en métadonnée ont rouvert, puis le patch de production a été exécuté et toute la campagne relancée sans correction externe. Le rapport vert provient exclusivement des nouveaux fichiers natifs. L'encodage binary16 est RNE ; overflow vers infini refusé explicitement. Les tiles racines 4096³ restent f32 conformément à RootNode::writeTopology, alors que le fond est ramené binary16 puis écrit en largeur f32. Raw, ZIP, active-mask, ZIP+mask, vrai fond non nul, tiles actives/inactives et vecteurs sont comparés. Le test Rust vérifie ties/subnormaux et zéro signé ; Python compare les valeurs, pas le signe binaire de zéro.
- `read_sparse_mapped_grid` active la lecture NonlinearFrustumMap; `position_to_world/index` applique le frustum puis la seconde matrice affine, et inverse la chaîne. Le précédent `read_sparse_grid` refuse toujours le non-affine pour protéger les consommateurs historiques. Les positions et inverses sont comparés pour un frustum produit via Blender et pour un frustum natif à matrice cisaillée et traduite.
- Le vrai `grid.copy()` de Blender donne un descripteur `instance_parent` non vide et `block_pos=0`. La lecture résout le tree du parent, conserve les propriétés/transformations du descripteur d'instance et refuse parent absent, type différent, cycles ou profondeur excessive. Re-export de l'instance par le writer actuel comme tree **indépendant** : contenu et transformation vérifiés, pas d'écriture d'alias physique revendiquée.
- Blosc2 : le fichier `tests/fixtures_codex_w2_volumes/blosc2/reference_manifest.json` identifie 21 chunks authentiques générés puis décodés par C-Blosc2 officiel 2.15.2.dev (wheel Python 2.7.1, SHA-256 wheel `a1a884f181a2a9612470bcd589794c7adda3eebdaed918e1a8b6e69683524b70`), header étendu **version 5**, LZ4/Zlib/Zstd, aucun filtre, shuffle/bitshuffle, blocs partiels/split, répétitions et zéro, memcpy. La 22e fixture est le C-Blosc1 Zlib v2 officiel `compat/blosc-1.11.1-zlib.cdata` du tag C-Blosc2 v2.6.1 (SHA-256 `53815cf8c096d6ad2641eed326b94a99de5aae841b4dbc9127c78f3724d1d1a8`), données int32 croissantes 1 million. Le test natif compare **tous les octets** des 22 flux et teste troncation/budget. Le codec Zlib v2 est bien l'enum 3 (0x60), pas 0x40.
- Génération de fixtures : `python tests/differential/generate_codex_w2_blosc2_reference.py <chemin-vers-DLL-officielle>` dans un espace où les fixtures n'existent pas déjà; refuse écrasement. Le Rust de production n'a aucune dépendance DLL C. Les DLL de test et wheels ne font pas partie des livrables : ne pas les ajouter au dépôt. Spécification officielle : https://blosc.org/c-blosc2/format/chunk_format.html ; sample v2 : https://github.com/Blosc/c-blosc2/tree/v2.6.1/compat . Le Blender épinglé embarque C-Blosc1 1.21.1 (versions.cmake) et non C-Blosc2. La version **3 alpha** (tag v2.0.0a5) et 4 sont non vérifiées, même si le chemin borné existe; le ZIP source officiel a été identifié, pas compilé pour ne pas retarder la campagne principale. Dictionnaires, filtres delta/plugins, BloscLZ, VL/lazy/données non initialisées et conteneurs cframe/sframe restent hors couverture. Pas de preuve d'une archive VDB Blender réellement compressée en Blosc2.
- Les variantes historiques, types vectoriels/sparse plus exotiques et les PointDataGrid OpenVDB sont encore partiels.

## Mantaflow : 48 EXACT_MATCH (format UNI), 2 QUALITY_COMPARISON (solveur)

`mapping/codex_w2_volumes_mantaflow_report.json`, SHA-256 `e592bb67d0dcd291ef4df21f6b07c8858dca5cc5853be563090efd5074a289ae`. Deux vrais bakes Blender 16³ / six images (liquide cube géométrique et smoke/heat cube géométrique non nul). 18 fichiers pp/pVel/vel et 30 fichiers density/flame/heat/shadow/vel, tous transcodés et comparés **octet à octet après décompression gzip** par Python indépendant. Natif : `aether_io::vdb_dense::manta_cache`, MNT3 grilles int/f32/vec3, PB02 positions+flags, PD01 vec3/raw words 4 octets (type ambigu donc les bits conservés, pas de guess). Headers, info, time, dimensions, CRC32 gzip, tailles, bornes et corruption sont vérifiés. Ce test n'est pas une réouverture du cache complet par Blender, et n'implémente pas le config .uni, BPHYS, mesh, point-grid OpenVDB, caches secondaires/4D, format legacy.

Natif dans `aether_volumes::mac` : champs U/V/W sur faces, pression Poisson PCG avec murs Neumann/air Dirichlet, gauge par composante fermée, report divergence/résiduel physique; transferts trilineaires P2G/G2P, mélange PIC/FLIP, extrapolation bornée, midpoint, CFL et rollback si budget dépassé. La collision voxel statique est split-axes, pas fractions cut-cell ni obstacles mobiles. Projection discrète simple air/p=0, pas ghost-fluid surfacique, viscosité, APIC, tension de surface, fraction liquide, niveau adaptatif, multigrid Mantaflow. Re-seed déterministe optionnel conserve IDs dans les cellules occupées ; reconstruction union de sphères SDF + halo/surface nets a passé le test manifold natif, pas le mesher Mantaflow.

Replay comparatif : initialise **une fois** les marqueurs/vel et smoke/heat/vel de l'image 1 authentique; conversion de temps et unités issue de fluid.cc DT_DEFAULT=0,1 ×25/fps ; exécute ensuite 5 images natives (pas de réinjection des résultats Blender). Comparaisons qualitatives :

| Mesure | Natif vs Blender |
|---|---|
| Liquid COM, max distance | 0,079641368m |
| Liquid divergence native RMS max | 1,13512565e-8 |
| Marqueurs f1→f6 | natif 644→644, Blender 644→647 |
| Gas centre de masse vertical, max | 0,053846962m |
| Dérive masse smoke native | 9,8600e-16, Blender 288,252→289,092 unités |
| Gas divergence native RMS max | 2,19242164e-9 |

`aether_volumes::gas::GasFire` projette le flux, déplace les scalaires avec splat conservatif, brûle fuel borné (seuil température), chaleur et fumée, refroidissement/dissipation exponentiels. Test natif de bilan fuel/mass + obstacle : passé. Le bake comparatif est smoke/heat, **pas** comparaison de combustion ou fire/noise. Les deux cases de replay sont QUALITY_COMPARISON avec seuils COM fixés avant essai (0,12m liquide, 0,20m gas), pas un match numérique des trajectoires.

## Physics : 1 NUMERICAL_MATCH, 2 QUALITY_COMPARISON (Blender)

`mapping/codex_w2_volumes_physics_report.json`, SHA-256 `4999997475c1deac291ec7ebd93cafc0ef8eb64d87c2b1e787bc1e65ba33e28a`. RigidBodyWorld::step_continuous : évènements TOI chronologiques sphères/sol et sphères/sphères, conservation impulsion, friction Coulomb et reliquat de temps, masse zéro statique; tests natifs pair rapide et sol passed. Vraie chute Bullet :

- chute libre avant collision f1–12, erreur max 1,52588e-7m (8 sous-pas/f=24);
- première hauteur minimale f18, Blender 0,52088845m / natif 0,52088867m, pas de pénétration, mais rebond max trajectoire 0,563465m, hauteurs post-rebond 2,457m vs 2,096m (QUALITY_COMPARISON, restitution différente).

`aether_physics::rigid3d` ajoute orientation quaternion, tenseur inertie, SAT OBB, sphère/OBB, contacts de coins contre sol, friction impulsion cumulée et ball joint, sous-steps bornés. Boîte inclinée bascule/retombe dans test natif. OBB/OBB contact par support midpoint seulement (sans clipping complet), pas de préchauffage, sleeping, concave mesh, contraintes Bullet larges, CCD rotation continue. **Cas rouge conservé** : ancre du joint à -0,1m dans sphère fixe rayon 0,2m, collision des corps couplés également active, joint et contact contradictoires. Rapport natif max_joint_error=0,0791293m, max_penetration=0,0504910m, KE=11,608J. Une autre fixture physiquement compatible (ancre -0,25m à l'extérieur) passe seuil erreur 0,03m sans modification du solveur. Ce n'est pas une correction du cas rouge. Test négatif de ce cas préparé `codex_w2_rigid3d_conflict.rs.pending`, à exécuter au prochain lien, pas compté dans les 80.

`ClothSimulation::step_xpbd` accumule les multiplicateurs XPBD par sous-pas, poids inverse masse, pins/previous_dt, collisions BVH par advancement conservatif et pushout normal, contact vertex/triangle positionnel borne/exclusion one-ring; contrôle one-constraint 1 vs 20 itérations identique, traversée plane ouverte évitée. Comparaison Cloth Blender 20 images : pin drift 0 dans les deux, centre z libre passe 1,5 à 0,853m Blender et 1,117m natif; RMS final 0,430062m. Différence de modèle, pas égalité. Collision VF/EE continue, brosses/souplesse couture, pression/torsion, obstacle animé et comparaison self-contact restent.

`ParticleSystem::step_swept`, SurfaceEmitter triangles area-weighted, EmissionClock carry et RNG, drag exponentiel, swept ground/BVH, durée de vie; cache `FrameCheckpoint` format AETSIM02 CRC32 et FrameCache versionnée, écriture create_new non destructive, validation schéma bornée, reprise état/PRNG f64 bit-exact (test). Pas de système Blender hair, enfants, emitter textures, collision objets mobiles, ni compatibilité format Blender BPHYS démontrée.

## Etat restant / prochaines campagnes

Le registre atomique `mapping/codex_w2_volumes_ledger.json` distingue EXACT/NUMERICAL/QUALITY/PARTIAL/UNTESTED. Les 92 + 50 + 3 assertions différentielles W2 sont complémentaires, pas un dénominateur de tout Blender; ne pas les additionner aux 98 W1 sans dédoublonner comportements. À poursuivre : joint incompatibilité option de filtrage collision liée + négatif, étendre frustum/instances en écriture alias véritable, compiler référence alpha v3 authentique, broad Alembic clocks/transforms SubD crease/corners/holes/face sets, variantes VDB types/point grids/legacy, cache Blender relu après transcode (pas seulement payload), niveau liquide ghost-fluid/viscosité et collision obstacles mobiles, cloth dihedral/VF/EE, Bullet rotations/manifolds/joints comparaison indépendante et hair/particules. Les sources sont gelées en attendant la prochaine coordination de lien.
