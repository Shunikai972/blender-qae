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

## Tour R3 — alias physique, codec alpha et horloges

**Rust : 83 tests uniques verts sur sources R3 (62 anciens + 21 W2/R3).** Le test négatif `codex_w2_rigid3d_conflict` a été exécuté, RC0, précisément parce que le modèle reportait encore le conflit : résidu de joint >0,03 m et pénétration >0,02 m. Il ne valide pas le cas contradictoire.

**OpenVDB : rapport R3 remplace R2** `mapping/codex_w2_volumes_vdb_report.json` SHA-256 `d844db82126eb292cdfa9e5709b8bede200ce2e3e6df1f93a6cd67f9325cd260`, 101/101 assertions, 90 EXACT_MATCH +11 NUMERICAL_MATCH, erreur max 3,5527136788e-15, RC0. Ne pas additionner 92 +101. `write_sparse_archive_with_instances` construit de vraies instances block_pos=0, type hérité et parent antérieur validé; chaînes d'alias normalisées vers le tree source. Le binding indépendant Blender a confirmé `sharesWith` entre les deux grilles relues et métadonnées utilisateur distinctes. Import/roundtrip avec tree expand reste également testé. Anciennes API toujours disponibles.

**C-Blosc2 alpha réellement vérifié** : tag officiel C-Blosc2 `v2.0.0a5`, ZIP source SHA-256 `af1c8977a68318ff2184e4d5f2b2044c819e1a4691db936657c0e28998019b23`. Build référence dans `target/codex_w2_volumes/reference_blosc2_alpha`, zéro installation et zéro source modifiée; LZ4 interne du tag, Zstd externe (les appels dictionnaire de l'alpha n'étaient pas gardés quand Zstd était désactivé). Commande CMake utilisée : 

```powershell
cmake -S <source-alpha> -B target/codex_w2_volumes/reference_blosc2_alpha -G Ninja "-DCMAKE_C_COMPILER=D:/msys64/ucrt64/bin/gcc.exe" "-DCMAKE_BUILD_TYPE=Release" "-DCMAKE_POLICY_VERSION_MINIMUM=3.5" "-DCMAKE_C_FLAGS=-include assert.h" "-DCMAKE_PREFIX_PATH=D:/msys64/ucrt64" -DBUILD_STATIC=OFF -DBUILD_SHARED=ON -DBUILD_TESTS=OFF -DBUILD_BENCHMARKS=OFF -DBUILD_EXAMPLES=OFF -DDEACTIVATE_LIZARD=ON -DDEACTIVATE_SNAPPY=ON -DDEACTIVATE_ZLIB=ON -DDEACTIVATE_ZSTD=OFF -DPREFER_EXTERNAL_ZSTD=ON
cmake --build target/codex_w2_volumes/reference_blosc2_alpha --parallel 2
$env:AETHER_REFERENCE_DLL_DEPENDENCIES = "D:\\msys64\\ucrt64\\bin"
python tests/differential/generate_codex_w3_blosc_alpha.py target/codex_w2_volumes/reference_blosc2_alpha/blosc/libblosc.dll
```

La génération dans le dépôt où les fixtures existent déjà refuse leur écrasement. 18 chunks v3 authentiques générés/décodés par cette DLL, 6 via NOLOCK, 6 via context API extended et 6 plain header. 40 chunks au total = 18 v3 alpha, 21 v5 étendus, 1 v2 Zlib officiel (40 assertions de données à l'intérieur d'**un** test Rust). Le v3 alpha fait bitshuffle seulement si le nombre d'éléments du bloc est un multiple de 8 (preuve code upstream + données à groupe partiel réelles) ; le v5 transforme les groupes complets et copie le reliquat. Les manifests `reference_manifest_v3.json` (SHA `466ff593e2f072539977884c74b82a68f9ea20076e7e71a66a60b94dfdcdb94f`) et `reference_manifest_v3_ctx.json` (SHA `03634fb90dd2031590bc34293f610b154402460f9f10ccf90c4f6954dc56e0f8`) identifient les sources; le NOLOCK f0 demande no-filter mais l'alpha conserve le shuffle des paramètres par défaut, d'où les vrais champs header plutôt que déduire le filtre du nom. Version4/dictionnaire/delta/codecs supplémentaires restent non vérifiés. ZIP, DLL et roues téléchargées ou compilées sous tests/target à exclure des commits.

**Alembic R3 : amélioration mais banc indépendant ROUGE.** `export_ogawa_hierarchy_timed/stream_timed` accepte uniform/cyclic/acyclic (tracks partagés 1..255), rebinde clock sans altérer payload. La constante officielle `AcyclicTimePerCycle=DBL_MAX/32` corrige l'ancien test `period>1e307`; tests Rust acyclique/cyclique et invalides OK. `OgawaObject::xform_sample/xform_at` lit ordres/hints/channels XformOp et compose matrice locale row-vector; `OgawaIndex::world_xform_at` respecte héritage conditionnel. Vraie fixture Blender `T52022-inheritance.abc` : translation child f64=1,9999999552965164 (le test Rust ne remplace pas le raw par 2 arrondi), `.inherits=false` et parent ignoré, OK. Blender indépendamment affiche 2,0 f32. Cependant l'exemple indépendant `verify_codex_w3_alembic.py` a **échoué** avant importer les fichiers d'horloge, à cause de `cube-rotating1.abc` : `.ops` a count logique10 mais 1 payload physique constant, clock0 max_samples1. Le sélecteur demandait un sample time inexistant. Patch prévu : court-circuiter les propriétés réellement constantes vers sample0, puis rejouer le SDK `abcls -t` et Blender. Les horloges et matrices non uniformes ne sont donc pas encore validées en échange réel. Pas de correction source pendant freeze.

## Tour R4 — correctif ABC, tags SubD et contrat G-7 pour Gemini (tous bancs RC0)

**Rust final R4 : 86 tests uniques (62 historiques et 24 nouveaux W2/R3/R4), 0 échec/ignoré.** Tests additionnels : vrai `cube-rotating1.abc` 10 samples logiques/1 payload physique constant, SubD tags + longueur invalide, sparse affine stream avec indices extrêmes, masque et budget. Build six exemples RC0. Le total 86 inclut les 83 R3 et précédents, ne pas sommer.

### Alembic horloges/transformations : défaut R3 corrigé

`OgawaObject::xform_at` utilise désormais sample 0 lorsqu'une propriété possède réellement un seul payload physique (même si le nombre logique annoncé est supérieur). Le cas rouge `cube-rotating1.abc`, `.ops` logical10 /physical1/clock0 max1, a été reproduit puis corrigé sans supprimer la fixture ni diminuer son contenu. Rapport `mapping/codex_w3_volumes_alembic_report.json` SHA-256 `0bbbd8694853eae82cccceb023a3436e578e4c1de7172e8f133878ea9da435b6`, **6/6 assertions** (2 EXACT_MATCH, 4 NUMERICAL_MATCH). Vraie importation Blender de T52022-inheritance : erreur maximale 4,470348e-8 m (source f64, Blender f32); cube animé 10 frames, test basis points, erreur 5,960464e-8. SDK `abcls -t` lit réellement l'acyclique `0,0.125,0.5,1.25` et le cycle `0.5` start times `0,0.125` ; deux archives natives ouvertes dans Blender, translations aux quatre temps correspondants 0,1,2,3 sans erreur. Tolérance de l'inheritance est 2e-7 après identification raw f64 documentée R3 (1,9999999552965164 vs affichage Blender 2), pas une correction opportuniste du résultat. La composition des op types/hints est implémentée, les fixtures indépendantes valident ici translations et matrices, pas toutes les piles pivots/axis-angle, animations individuelles de clocks ou writer inheritance.

Rejouer : `python tests/differential/verify_codex_w3_alembic.py` (ou `--no-build` après exemple R4).

### Alembic SubD : 13/13, comparaison SDK et bpy séparées

`OgawaMeshExtras::subd_tags` et `OgawaObject::subd_tag_sample` : chaînes crease/longueurs/sharpness, corner indices/ sharpness et holes en POD d'origine; indices et longueurs/sharpness finies validées pour chaque mesh. Test natif de chaîne longueur3 (pas une consommation Blender), holes et entrée invalide passée. Rapport `mapping/codex_w4_volumes_subd_report.json` SHA-256 `142fbe883621a22fecfbcf6d7a01fd37e47497fda609f78cca77532d8be31f9a`, 11 EXACT_MATCH SDK (5 propriétés d'un source Blender authentique, 6 propriétés du writer natif, dont hole), 2 NUMERICAL_MATCH Blender (erreur 0). Le writer natif crée les sharpnesses 2,5 et 0,625 pour les edges (0,1)/(0,2), 5,625 pour le coin3, et le lecteur indépendant Blender restitue exactement les attributs crease_edge 0,5/0,25 et crease_vert 0,75. La conversion Blender 4.4+ est sqrt(sharpness*0,1). Le SDK a lu la propriété holes[0] ; Blender n'expose pas cette consommation, **pas** de claim de suppression de face ou limite subdiv. Face sets, boundary interpolation, schéma/limites arbitraires restent. Rejouer : `python tests/differential/verify_codex_w4_subd.py`.

### G-7 OpenVDB sparse streaming CPU : contrat consommable par Gemini

Le document `docs/CODEX_GEMINI_VDB_INTERFACE_W2.md` SHA `1bf72bba3c8ab019bb9864abd0c142921c4561b987c27ce2e97eb955e15c8384` décrit `SparseGrid::affine_stream_view`, `SparseAffineStream`, budgets, stats, background/transform+inverse, tuiles entières et blocs feuilles empruntés incluant inactifs non-background et masque activité. Pas de densification; frustum explicitement refusée par cette interface affine GPU. Banc VDB R4 **107/107 assertions** (96 EXACT_MATCH, 11 NUMERICAL_MATCH), remplace 101 R3/92 R2, SHA-256 `de000be7984c10802c4f2fb6ea3013877951e0056bb74054283d0d4c605c4464`, max3,5527136788e-15. Fixture Blender réelle augmentée d'un voxel actif coordonnée x=-1 000 000, bornes `[-1000000,0,-32]` à `[8191,8191,8191]`; 68 719 477 253 voxels actifs, 5 voxels actifs en feuilles, 3 tuiles et 2 feuilles total. CPU source logique 4 571 octets scalar, 12 795 vec3, sans matérialiser la boîte. 6 nouveaux contrôles counts/bounds comparés au binding officiel, plus checks natifs masque/valeurs/inverse et budgets. Gemini seul implémente/valide le streaming GPU; aucun fichier rendu touché.

**Restes inchangés** : OpenVDB autres types et PointDataGrid/C-Blosc2 filters/legacy, Alembic mixed per-track clocks et arbitrary op stacks/face sets, BPHYS et replay cache complet, FLIP ghost-fluid/viscosité/obstacles mobiles et Mantaflow full fire, cloth continuous VF/EE/dihedral/pressure, complex Bullet/hair, etc. Les reports R2 Mantaflow/physics restent les dernières comparaisons de leurs comportements (sources concernées inchangées). Le registre W2 est mis à jour avec preuves/limites, aucun 100 % global.

## R5: double precision, integer vectors, FaceSets and real linked-collision/cache playback

Link fifth campaign (90 unique Rust tests, RC0; preceding 86 contained, not added to them) with A4 exclusive IO/physics edits. Test hash manifest in `mapping/codex_w2_volumes_ledger.json`.

- `vdb_dense::read_sparse_f64::<1/3>`, `read_sparse_mapped_f64`, `read_sparse_vec3i`, `SparseGrid::from_double_background`, `set_double_voxel`, `insert_double_tile`, `from_int_vector_background`, plus typed int-vector methods. Archive writer adds `Double`, `Vec3d`, `DoubleHalf`, `Vec3dHalf`, `Vec3i`. True full-width values (including f64 9007199254740996 and 1e-100, signed int32 extrema/16777217) are not narrowed. Full-double half conversion follows the upstream float32 intermediate; root tile remains full-width. Two new native tests cover four full-width encoding modes, negative half overflow, signed-zero bit handling, mask/transform retention and budgets. Real Blender OpenVDB source/readback across RAW and ZIP+MASK: 30 EXACT, zero failures, `verify_codex_w5_vdb_types.py --no-build`, `mapping/codex_w5_volumes_vdb_types_report.json` (SHA ADE23ECB...D1EC).
- `OgawaMeshExtras.face_sets` and `OgawaIndex::face_sets_sample`: membership using original polygon indices, independent property clocks/sample bounds, exclusivity hint, per-frame overlap validation; negative tests reject unsorted/duplicate/out-of-range/negative IDs and exclusive overlap. Actual Blender material split reference (Ruby/Azure), native animated swap, SDK independently reads 2 reference and 4 native sample memberships +2 exclusivity statuses. Actual Blender independently imports frame1 correctly. Frame2 does **not** update material slot assignment on this topology-preserving animation even though SDK reports swapped membership: retain PARTIAL, not failure of SDK values, not parity of Blender animation. 9 EXACT +1 PARTIAL, `verify_codex_w5_facesets.py --no-build`, JSON (SHA E0A0F8B4...722D). SubD+FaceSet and all boundary modes not established.
- `BallJoint3D.disable_collisions_between_linked_bodies` explicit opt-in, serde default false for existing serialized models. **Original conflict** inner anchor z=-0.1 relative to fixed sphere radius .2 and collision enabled retains negative test (residual>0.03m and penetration>0.02m). Same geometry with opt-in true resolves under native solver without contacts. Independent Blender POINT constraint fixture (separate initial geometry) max native-vs-Bullet COM error 0.0010644769668577414m, native anchor residual 0.001064453124999698m, Blender residual 1.1920928955078125e-7m, 0 native contacts. QUALITY only. `verify_codex_w5_linked_joint.py --no-build`, JSON (SHA CD45DB11...658C).
- `verify_codex_w5_cacheplay.py --no-build` creates isolated real Blender 16³ liquid/gas caches (six frames), transcodes 48 typed UNI records, independently checks raw decompressed equality and different compressed representation; copies a generated scene/cache and replaces only 18 liquid data UNI records. Config and saved .blend unchanged. Two independent Blender Blender 5.2.2 opens actually execute `bpy.ops.fluid.bake_mesh`. Six decompressed bobj mesh payloads byte exact, including normals and faces (648–662 vertices, 1292–1320 triangles), SHA per frame in `mapping/codex_w5_volumes_cacheplay_report.json` (SHA 5987D2E1...5AC9). No claim of native config/BPHYS/bobj encoding or solver parity.
- PointDataGrid remains **UNTESTED** in R5 (no production decoder): read-only preliminary real Mantaflow source probes identify 32/16/8 depth, multipass leaf-offset stream, P/U/particles_velocity descriptor; 4 leaves, 121 active voxels, 644 point records consistent with genuine UNI PB02 count. Counts alone do not prove attributes or spatial reconstruction.

All figures reference `d13f752e3b9c` binary. Independent reports distinguish 30/9/6 exact assertions from the single quality and partial animation cases; do not aggregate with historical or shared root test counts.

## R6: native typed OpenVDB PointDataGrid multi-pass reader

92 unique Rust tests RC0 (90 prior contained; two new codec/page tests in IO
lib). Actual `verify_codex_w6_point_data.py --no-build`: 18 real archives
across NONE, ZIP and BLOSC × depth 32, 16, 8 × two actual bake frames. Genuine
Blender 5.2.2 d13f752e3b9c with OpenVDB bindings supplies exact coordinates
and each active voxel's cumulative point-offset value, leaf counts, transforms
and half flags. Separately, a genuine Mantaflow UNI PB02/PD01 bake of the same
synthetic scene supplies 644 particles/frame (frame2 nonzero velocity).
Deterministic bipartite maximum matching gives a **bijection** for each archive;
no nearest duplication; per-point flags and codec-quantized velocity exact.
36/36 checks, 18 EXACT SDK and 18 NUMERICAL per-particle, zero failed:

| depth | max index position error (voxel) | max world position error (m) | tolerance (voxel) | max velocity vs codec |
|---|---:|---:|---:|---:|
| 32 | 7.908853596279382e-7 | 1.4829100493023843e-7 | 1.5e-6 | 0 |
| 16 | 0.00018984707211123507 | 3.5596326020856575e-5 | 0.00025 | 0 |
| 8 | 0.006496798496106888 | 0.0012181497180200414 | 0.0069 | 0 |

Half/mini actual velocity vs nonquantized UNI max 0.00041413307286822763.
All flags equal. SDK binding does not expose per-particle attributes in this
build: per-attribute reference is independent genuine UNI, not a fictional
OpenVDB attribute getter.

Public `aether_io::vdb_dense::{read_point_data_grid,PointDataGrid,PointDataBudget,PointDataRef,PointLeafBlock,PointAttribute,PointAttributeValues}`.
Borrowed typed column data Vec3f/I32; point iterator identifies column index,
voxel coord, P offset, index/world position. Bounded sparse storage: ≤8192 leaf
blocks, ≤2M points, ≤128MiB expanded attribute bytes, ≤256MiB archive, 2048
internal nodes (caller may lower limits). Genuine shared homogeneous descriptor,
constant stride 1, multipass read of uint16 leaf offset length (including raw
2048 byte sentinel), monotonic uint32 offsets, Null/Truncate/FixedPoint8 position
codecs, paged/unpaged uniform and nonuniform blocks, raw/ZIP/Blosc topology.
Explicit refusals for unknown codecs/types, groups, alias grids, heterogeneous
descriptor, variable/nonunit stride, empty point tree, inactive points,
nonempty internal point tiles, nonlinear transform, non-finite/out-of-voxel P,
truncated/extra pages/metadata/bytes/overflow. Actual example corrupts passes,
offset length and descriptor header, truncates source and exercises low budgets;
native tests independently reject malformed page headers and codec lengths.
No writer/cache replay yet, no general PointDataGrid parity. The preliminary
Python/official-Blosc investigations are not counted as production success.

Report `mapping/codex_w6_point_data_report.json` SHA
`e57e92e6e43614a773919457cf0fa87e2a555e82dbd659bd1ceb1f1468196c9f`.
No C/Python dependency in production reader.

## R7: native RAW full-width PointDataGrid writer and real OpenVDB cache replay

97 unique tests in consolidated campaign (92 R6 contained, one new A4 test,
four new shared IO/USD tests from A5 not credited to A4). Rust signed-coordinate
point leaf writer test checks local/world positions, exact signed int values,
typed metadata, invalid metadata/half writer rejection and native raw readback.

Public `write_sparse_archive_with_points` appends independent PointDataGrid
RAW trees with actual Ogawa-independent VDB multipass descriptors, sparse
internal masks, 0xffff raw offset marker, leaf cumulative offsets and original
typed null-codec full-width columns. Ordinary grid encoding caller-selected.
Checked archive/point budgets, duplicate names, signed leaves. Currently only
full-width null-codec input accepted for point writer; quantized source
explicitly rejected, no silent precision restoration or fake point aliases.
R6 reader still supports tested half/fixedpoint codecs. Manta application-specific
`file_base_resolution` vec3i and `file_voxel_size` float validated and preserved
in both point and ordinary grid metadata; derived stale file_bbox/count/memory
statistics dropped.

`verify_codex_w7_point_replay.py --no-build` generates genuine Blender 5.2.2
Mantaflow 16³ six full32 NONE OpenVDB data archives. Rust independently decodes
and **reconstructs both grids** (particles and velocity) rather than copying
source .vdb body. Native roundtrip compares typed point offsets and values
bitwise, active velocity regions and all 16³ samples incl inactive. Original
config/scene remain unchanged in copy; only six data archives replaced.
6 actual independent OpenVDB SDK reopen checks EXACT (masks/offsets/transforms,
metadata). Separate Blender process opens each .blend and executes
`bpy.ops.fluid.bake_mesh`. 6/6 decompressed bobj payload byte exact
(648–662 vertices, 1292–1320 triangles), including vertex/normal/topology.

**Separate negative consumption control:** third pristine isolated clone has
only frame3 data replaced with a different native output (frame1 VDB). Actual
frame3 bake_mesh output SHA changes from original frame3
`af10de84e2cf194fe12b6db4f3bf9d24a47a4d890b67271b6166deb77e31227f`
to `cb55cc6024fb03b38ef6f3652098429bc43a888e5fe6ea8ba2a00a777df25fee`,
exact original frame1 mesh SHA. This proves consumption of the replaced data,
not unrelated deterministic resimulation. Report counts 12 exact payload
comparisons plus one separate expected-change control; do not aggregate it
into 13 equivalent-payload assertions.

`mapping/codex_w7_point_replay_report.json` SHA
`ac45b9a61711b199d8e6c58d3afe473778a94f4da6c231877aa17b1332632fd7`,
all 13 checks passed/0 failed. No native bobj/config encoder or universal
Mantaflow solver parity; writer only full null codec point trees, not general
point construction yet.

## R8: native signed angular XPBD triangular cloth hinge

104 unique campaign Rust tests RC0 (97 R7 contained; +3 A4 tests below,
+4 shared A5 FBX tangent tests). Public `aether_physics::dihedral::dihedral_constraints`,
`signed_dihedral_gradients`, `xpbd::ClothSimulation::step_xpbd_with_dihedral`.
True signed radians dihedral constraint with analytic 4-vertex gradients and
accumulated XPBD multiplier per substep, separate from legacy opposite-vertex
distance bending; do not combine both for the same hinge unless intended.
Triangular manifold oriented rest mesh only; degenerate faces/invalid winding/
nonmanifold hinges rejected, diagnostic degeneracy count at runtime, finite
validated input and explicit iteration×hinge budget. Existing `step_xpbd`
calls internal with no hinges; unchanged distance API.

Native tests: centered finite differences of analytic gradients and translation
invariance; folded 60° triangular hinge constrained flat with three exact pins,
invalid winding explicit refusal; nonincident positional VF contact increases
separation 0.001→0.02m while opt-out negative remains 0.001 and no contact.
Self-contact is positional approximation only, not continuous VF/EE.

Actual real Blender 5.2.2 d13f752e3b9c ANGULAR two-triangle pinned gravity
hinge reference 40 frames, 24fps, B=.1/10. Source-derived mapping from pinned
upstream `SIM_mass_spring.cc` and `implicit_blender.cc`: frame-time solver
and gravity multiplier .001, stiffness angular B*edge*.1 divided across three
face vertices, equivalent SI fps² for this one-free-vertex unit-height triangle;
angular damping .5/9 in internal time (average velocity/force across triangle),
structural stiffness 50/mean edge × fps². No fitted parameters, no general
Blender-*all-cloth* conversion claim.

| Bend B | Blender final rad | Rust final rad | max angle err rad | final angle err | max free-vertex err m |
|---|---:|---:|---:|---:|---:|
| .1 | .7030420332257873 | .7066241383529152 | .036352715158670335 | .003582105127127866 | .03635217686100694 |
| 10 | .008680246784084019 | .00886815981650702 | .002486797550428967 | .0001879130324230014 | .0024867991481274704 |

Pin drift exact 0 in both; no degenerate hinge visits and correct stiffness
response. 3 QUALITY_COMPARISON (2 trajectories + trend), 0 failed. Gate set
before actual differential: max angle <.06rad, final <.015rad, max vertex
<.08m, pins <1e-6m. The earlier broad cloth 20-frame .430062m RMS divergence
remains PARTIAL and **is not replaced by this simpler hinge test**. Initial
shape-key rest-only preliminary Blender fixture did not move, no success claim
was made. No n-gon bending, continuous EE/self-collision parity, full implicit
Blender solver, cloth pressure/sewing or generalized damping conversion claim.

`verify_codex_w8_dihedral.py --no-build`; report
`mapping/codex_w8_dihedral_report.json` SHA
`d791410349fc065b51e79ad87fd4dc84faa3425b161c3654996a0cabed3df0e5`.


## R9 : cache disque BPHYSICS filtre Zstandard (Cloth et Soft Body)

Lecture native Rust via `aether_io::vdb_dense::bphys_cache::{read_bphys, write_raw_bphys, BphysFrame, BphysKind, BphysChannel, BphysValues, BphysBudget}`. Les masques de canaux et les types sont verifies, le filtre recalcule les deltas puis transpose les octets en ordre enregistrements (sans approximation numerique). Decodeur ruzstd pur Rust; le code de production ne charge ni Blender ni DLL de reference. Bornes explicites sur le nombre de points, le contenu decompresse, la fenetre Zstd et la structure de fichier, verification checksum/dictionnaire/contenu et refus des blocs tronques. Le writer produit un BPHYSICS RAW standard, pas un encodeur Zstd. Conservation des bits (y compris les zeros signes) lors de la reecriture.

**25 controles reels, RC0 : 24 EXACT_MATCH et 1 controle de consommation NUMERICAL_MATCH.** Six caches Blender Cloth type2 (16 points; masque 0x16: location, velocity, xconst), six Soft Body type0 (8 points; masque 0x6: location, velocity), caches authentiques avec marker3 (Zstandard filtre). Les 12 payloads natifs sont compares octet par octet a un oracle independant utilisant libzstd officiel et transpose/delta separes; puis les 12 fichiers RAW reconstruits sont effectivement rouverts dans Blender 5.2.2 dans deux campagnes cache original / cache Rust, `is_baked && use_disk_cache` verifies et listes de sommets evalues identiques. Controle de consommation distinct: ecriture de la coordonnee z du sommet Cloth 3 de la seule frame3 (+0.125 m); la coordonnee evaluee change exactement de +0.125 m et le voisin demeure identique. Ce controle exclut une simple re-simulation qui aurait masque l'absence de lecture du cache.

Rapport `mapping/codex_w9_bphys_report.json` SHA-256 `7d9b4a2e14c75573bbdb18c460f52e4e369fe3a0f6a9c796b302c7538996cbec`. Oracle DLL Zstd SHA-256 `48368ab0ca622d0ec12f41ce85d91f22866bf5da92c77a69a06483564c93816c` (utilise uniquement par la sonde, non distribue). Non-regression Rust campagne 109 tests RC0 uniques (62 historiques, 36 A4, 8 A5 partages, 3 EXR partages), deux nouveaux tests unitaires A4 de structures filtrees, caps, bits et refus malformed inclus. Ne pas additionner a nouveau les 104 du tour R8.

Limites: pas de parite solver Cloth/SoftBody/Rigid. Le type1 particule et type6 rigid-body n'ont pas de fixture Blender testee; le commutateur Blender 5.2.2 `rigidbody_world.point_cache.use_disk_cache=True` a lui-meme genere une EXCEPTION_ACCESS_VIOLATION dans ptcache_filepath / BKE_ptcache_toggle_disk_cache (adresse 0x2a); type6 disque reste UNTESTED, ni corrige ni retente dans upstream. LZO, LZMA, legacy/deprecated Zstd 4/8 non filtre, boids, extra-data et headers custom sont explicitement rejetes. Pas de revendication d'ecriture compressee ni des ensembles de canaux non testes.

Reproduction: compiler l'exemple natif `cargo build --offline --jobs 2 -p aether_io --target-dir target/codex_w2_volumes --example codex_w9_bphys`, puis `python tests/differential/verify_codex_w9_bphys.py --no-build` avec la DLL de reference locale selon l'aide du script et le Blender de reference. Le banc genere et rouvre ses propres scenes/cache synthetiques isolent les autres travaux.

## R10 — Cache disque Rigid Body type 6

La sonde isolée avec nom vide et index -1 reproduit le crash Blender 5.2.2 0xc0000005 (3221225477, sonde Python RC1). La pile montre ptcache_filepath via BKE_ptcache_id_clear puis BKE_ptcache_toggle_disk_cache, lecture à 0x2A. Dans pointcache.cc, BKE_ptcache_id_from_rigidbody accepte un objet nul pour la scène. Le chemin par défaut lit le nom du propriétaire et un index négatif déclenche une affectation via l'objet. La fixture fixe pc.name = "ProofRigid" et pc.index = 0 avant la sauvegarde et l'activation disque. Le crash reste présent dans Blender, upstream inchangé. La reproduction qui provoque le crash demande explicitement --probe-default et travaille dans un répertoire temporaire dédié.

mapping/codex_w10_rigid_cache_report.json mesure **6 EXACT_MATCH et 1 NUMERICAL_MATCH, RC0**. Six fichiers compressés type 6, masque 0x0A, un cube en chute libre, quaternion identité. Le module Rust décode puis réécrit en RAW. Blender rouvre les caches d'origine et les six caches natifs avec les mêmes translations et quaternions évalués. Une troisième ouverture après modification du seul Z de l'image 3 donne exactement +0,125 m. Ce test couvre le cache du corps rigide. Les rotations variables et la parité du solveur restent hors de cette mesure.

Compilation isolée rustc locale RC0, deux tests du module bphys_cache.rs rejoués 2/2 RC0. Le pilote temporaire target/codex_w2_volumes/r10build.py reprend le module complet, l'enum AetherError et ses implémentations extraites du code courant, ruzstd 0.8.3 et twox-hash 2.1.5 locaux. Aucun build Cargo complet A4 dans ce cycle. Reproduction intégrée prévue avec cargo build --locked --offline --jobs 2 -p aether_io --target-dir target/codex_w2_volumes --example codex_w10_rigid_cache, puis python tests/differential/verify_codex_w10_rigid_cache.py. La variable AETHER_RIGID_EXE permet d'indiquer le binaire isolé.

abc.instances et particle.hair restent UNTESTED. Les instances OpenVDB ne testent aucun partage topologique Alembic. Les données de cache rigide ne mesurent ni la fixation de racine ni l'interpolation des mèches.
Rejeu R9 avec le binaire historique codex_w9_bphys.exe et sortie isolée target/codex_w2_volumes/r10/replay_w9.json, 25/25 RC0 (24 EXACT, 1 NUM). Aucune recompilation du binaire R9.
Rejeu intégré postérieur au test isolé. Cargo build --locked --offline --profile test dans target/codex_w2_rigs pour codex_w10_rigid_cache RC0, puis AETHER_RIGID_EXE dirigé vers cet exemple, même vérificateur 7/7 RC0. Le défaut du cache sans nom reste ouvert.

## R10 suite — Instances Alembic et interpolation de mèches

Les deux lignes auparavant UNTESTED deviennent PARTIAL après confrontation aux sorties évaluées de Blender 5.2.2 d13f752e3b9c. Bilan A4 sur 44 lignes, 9 EXACT_MATCH, 2 NUMERICAL_MATCH, 6 QUALITY_COMPARISON, 27 PARTIAL, aucun UNTESTED, CONTEXT_REQUIRED ou FAILED dans les statuts de ligne. Le crash du cache par défaut reste consigné à part.

- **abc.instances**. Le banc verify_codex_w10_instances.py exporte un Ogawa puis le réimporte dans Blender. Deux instances de collection partagent la géométrie déformée par clé de forme. Chacun des trois instants sélectionne le bon échantillon de la propriété du prototype via OgawaIndex::shape_property_at, conserve le transform du parent de l’instance et partage les mêmes objets de propriété en Rust. Positions monde, tailles et indices des faces après inversion du winding, 6/6 EXACT_MATCH RC0. Le pilote Rust confirme le rejet des références absentes, cycliques et pendantes. Le partage de sous-arbres virtuels, les références de transform et l’écriture native d’instances restent à vérifier. Rapport mapping/codex_w10_instances_report.json.
- **particle.hair**. Le nouveau sample_parent_hair interpole les clés uniformes avec les bases Cardinal et B-spline et duplique les extrémités. Le banc verify_codex_w10_hair.py compare aux coordonnées co_hair du système évalué sur un émetteur tourné et translaté. Deux bases, deux résolutions, trois mèches, 156 points, 12/12 NUMERICAL_MATCH RC0, maximum 5,675108e-7 m pour une tolérance de 2e-6 m. Un test Rust de bornes et valeurs non finies 1/1 RC0. Les ressorts, la dynamique, les mèches enfants et les temps non uniformes ne sont pas couverts. Rapport mapping/codex_w10_hair_report.json.

Exécution rustc isolée sans Cargo. Pour Alembic, modules complets ogawa_index et ogawa_xform plus les lecteurs de groupes, données, validation d’archive, conversion half et types extraits des sources réelles. Deux avertissements dead_code propres au sous-ensemble (group et schedule). Pour hair, module hair_path.rs complet et erreur AetherError extraite. Pour rejouer avec les crates intégrées, construire les exemples codex_w10_instances (aether_io) et codex_w10_hair (aether_physics) en cible target/codex_w2_volumes avec --locked --offline puis lancer les bancs dans tests/differential. AETHER_INSTANCE_EXE et AETHER_HAIR_EXE permettent le choix explicite des binaires.
