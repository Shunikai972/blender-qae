# AETHER Codex W2 — Rigging et formats

## Limite et méthode

Périmètre exclusif A5 : animation, rigging, DNA, IO hors Alembic/VDB. Base 182600aac2d125239d8029b599d26f445d6458b5. Blender 5.2.2 LTS d13f752e3b9c. Travaux simultanés Gemini et cinq autres agents protégés ; pas d'édition des files communes A4 ni de Cargo global. Registre atomique : `mapping/codex_w2_rigs_ledger.json`. Les travaux en cours et les omissions y restent visibles. Ne pas additionner les tests de différentes révisions d'une même fixture.

## W2 R1 (premier lien)

- Prise de créneau exclusive avec A2/A4/A6. Compilation initiale code 101 (faute de fermeture de délimiteur dans une closure), correction réelle et rebuild code 0.
- Tests ciblés Rust code 0, 10 passés : 5 nouveaux (deux FBX orienté, trois animation NLA), 5 historiques W1, aucun échec/ignoré.
- `verify_codex_w2_rigs.py --no-build` : code 1, 5/6 mesures réussies. 2 sont des différentiels Blender réussis; 3 sont des roundtrips Rust; 1 vrai différentiel Blender échoue et n'est pas caché. `mapping/codex_w2_rigs_fbx_report.json`.
- Une vraie archive produite via `bpy.ops.export_scene.fbx` depuis Blender contient cinq os non alignés, une branche, quatre influences, liaisons connectées et déconnectées, ainsi que TRS animés. Lecture Rust native du FBX exporté, avec mesure de positions monde aux cinq instants : max 2,3610526e-7 ; appartenance/poids de tous les groupes exacts. La lecture native ne dépend pas de Blender.
- Le nouveau chemin `export_fbx_oriented_rig_motion` prend le repos parent-local orienté, compose les world binds et sérialise leur inverse; conversion quaternion→Euler XYZ en gardant la branche angulaire continue pour les clés successives. Matrices de bind exactes à la relecture Rust, matrices monde à 7,946e-8, sommets à 6,73e-8. Repos rigide seulement; pas d'interpolation SLERP générale dans FBX.
- La comparaison export→Blender monde R1 échoue à 3,4489083. Une inspection des tableaux complets confirme la réflexion de Z même au repos. Expérience de diagnostic sur copie temporaire (pas un test natif réussi) : uniquement corriger l'entier FrontAxisSign du FBX émis de +1 à -1 réduit l'erreur sur les 36 composantes à 1,7134673e-7. L'original reste dans son rapport rouge jusqu'au rebuild.
- `verify_codex_w2_rigs_animation.py --no-build` : code 0, 10/10 cas, 1 EXACT_MATCH + 9 NUMERICAL_MATCH. Max 1,9329554e-6 (FCurve BKE handles). Clé constante intermédiaire exacte; poignées non pondérées en dehors du segment raccourcies avec conservation de pente (BKE_fcurve_correct_bezpart), extrapolation linéaire par les poignées extérieures. NLA: échantillonnage explicite d'actions slottées et de strips, échelle 1,5, deux répétitions, endpoint final et reverse, extrapolation HOLD_FORWARD; modes REPLACE/ADD/SUBTRACT/MULTIPLY/COMBINE, échelle positive multiplicative et absence de canaux. Combinaison quaternion est couverte par un test Rust, pas encore comparée réellement à Blender. Transition/métas, influence animée, déformation mixte arbitraire et action layers multiples restent ouverts.
- Références Blender : `source/blender/blenkernel/intern/fcurve.cc`, `nla.cc`, `anim_sys.cc`, `extern/ufbx/ufbx.c`, `source/blender/io/fbx/importer/fbx_import_armature.cc` ; glTF en préparation `scripts/addons_core/io_scene_gltf2/io/imp/gltf2_io_binary.py`.

### Reproduire (bootstrap du projet, 2 jobs)

```powershell
cargo build -j 2 --target-dir target/codex_w2_rigs -p aether_io -p aether_animation --example codex_w2_rigs --example codex_w2_animation
cargo test --profile dev -j 2 --target-dir target/codex_w2_rigs -p aether_animation -p aether_io --test codex_w2_animation --test codex_w2_rigs --test codex_rigs
python tests/differential/verify_codex_w2_rigs.py --no-build
python tests/differential/verify_codex_w2_rigs_animation.py --no-build
```

L'option no-build suppose le binaire réellement fraîchement compilé. Tous les scripts génèrent des fixtures déterministes éphémères sous tests, sans écriture de projets utilisateur ni accès à des assets personnels. Le profil dev n'est pas une mesure de performance release.

## W2 R2 : 24/24 mesures (19 Blender + 5 natives), 10/10 tests Rust ciblés
La R1 reste archivée (`mapping/codex_w2_rigs_fbx_report_r1.json` et `codex_w2_rigs_animation_report_r1.json`). R2 : les trois exemples compilés RC0 en 17,29 s dans le profil dev, et suite ciblée RC0 en 10,28 s (5 tests W2 + 5 de W1). Pas de double cumul R1/R2.
- FBX : 6/6 mesures (3 Blender, 3 roundtrips Rust). Seul changement FrontAxisSign (-1) sur le nouveau chemin orienté, ancien writer préservé. World-space Blender 3,4489083 → 1,7134673e-7 ; fichier FBX auteur Blender inchangé 2,3610526e-7. Matrices binds native exact, world/vertices native <8e-8. Rapport SHA-256 `431fa5ee721d27516588da9fa1960a604c818d257a0a32d50968673ef9c42b53`.
- NLA et FCurve : 11/11 Blender, 1 exact + 10 numériques. Nouvelle preuve COMBINE quaternion X/Z non commutative, signes + et - à influence 0,37. Le quaternion d'animation n'est pas forcé à w positif : Blender pow_qt_fl_normalized conserve l'arc signé. Écart max du cas 5,1529946e-8, max campagne 1,9329554e-6 (Bezier). Rapport SHA `85ecc8f8fbc64a86bd465879bac880c66418bacbf6629b635bfa3429e409407d`.
- Nouveau GLB : 7/7 mesures (5 Blender, 2 validations négatives natives). Les accessors sont contrôlés par plage/stride/largeur, lecture zero-base sans bufferView, overlay sparse d'indices U8/U16/U32 strictement croissants, poids/UV normalisés et allocations bornées. Fixture indépendante : deux primitives, six positions, deux UV layers normalisés U16/U8 dont un sparse, une base stridée et une base sparse seule, morph sparse distinct dans chaque primitive, deux matériaux. Toutes les positions, poids du morph, labels, matériaux et UV par coin exacts après conversion explicitement fichier Y-up → Blender Z-up et inversion V ; offsets du morph 1,49e-8. Cas négatifs duplicate/out-of-range refusés (pas de succès silencieux). Rapport SHA `497c9d519f927444ef87b735957f48c845e0c4804b3655159a10a2fd16f23db8`.
- Détail des statuts : 9 EXACT_MATCH et 15 NUMERICAL_MATCH. Les 5 preuves natives ne sont pas des différentiels Blender. Les précédents historiques W1 ne sont pas ajoutés. Le ledger conserve les comportements manquants, notamment calques/cubiques FBX, glTF KHR, scènes et versioning DNA, généralisation USD, contraintes/iTaSC, EXR et autres.

Commandes supplémentaires :
```powershell
cargo build -j 2 --target-dir target/codex_w2_rigs -p aether_io -p aether_animation --example codex_w2_rigs --example codex_w2_animation --example codex_w2_gltf
cargo test --profile dev -j 2 --target-dir target/codex_w2_rigs -p aether_animation -p aether_io --test codex_w2_animation --test codex_w2_rigs --test codex_rigs
python tests/differential/verify_codex_w2_rigs.py --no-build
python tests/differential/verify_codex_w2_rigs_animation.py --no-build
python tests/differential/verify_codex_w2_rigs_gltf.py --no-build
```
Prochaine tranche DNA/override : fixture liée créée/rechargée par véritable Blender (location, scale, deux opérations REPLACE ; aucune preuve Rust annoncée). Le parseur détaillé listbase/property/op est préparé séparément, production non modifiée au checkpoint R2 ; prochain créneau nécessaire.

## W2 R3 : DNA sincère, opérations d'override et fichiers legacy

Build avec --locked RC0, 16,29 s ; tests historiques DNA RC0, 8/8 (7 unitaires + standalone wave84, 0 échec/ignoré), 12,17 s. Le seul changement de résolution Cargo est l'ajout de la dépendance directe à aether_dna : miniz_nrp =0.4.0, déjà présent et transitivement utilisé, fonctionnalités std sans zip. Cargo.lock ajoute une seule entrée dans la liste de dépendances DNA ; SHA post-campagne 41c399dfb1520db0bba7c5441f37c1f3fa3a379df154cb03ece2d20858686fe5. Le format gzip/DEFLATE est décodé natif (checksum/CRC de chaque member, concaténation, limite cumulative 512 MiB) et ne nécessite pas Blender.

### Override/library
Vrai Blender crée le fichier library.blend, lie l'objet SourceObject, crée un override et édite location/scale. Le modifier distant ReferenceBevel change de largeur, AddedSmooth est ajouté localement après lui. Sauvegarde .blend puis réouverture complète Blender. Le lecteur Rust suit les listes d'IDOverrideLibraryProperty et d'operations selon SDNA, vérifie types, prev/next/last, chaînes null-terminées et cycles. Les noms d'ID référence/original sont lus dans leur taille SDNA.
9/9 EXACT_MATCH, dont 7 comparaisons Blender : chemin relatif //library.blend, deux identités, location, scale, les deux noms et ordre des modifiers, les six propriétés RNA et tous leurs champs d'opération. INSERT_AFTER identifie les indices référence 0/local 1 et les deux noms. 2 gardes natives séparées : pointeur référence non nul/distinct et rejet d'une liste corrompue cyclique. Le reader inspecte les opérations, il ne prétend pas simuler tous les callbacks/versions/écrire des overrides arbitraires. Rapport SHA f6c13f87d7a89eabb1fa68b04fa9d708ed9615c0693ace14a0f11f2b38308f66.

### Legacy
Vraies archives upstream : `io_tests/blend_parsing/BHead4.blend` (2.60, 32-bit pointer), `animation/cubesphere.blend` (2.62, 64-bit), `modifier_stack/array3.blend` (2.57, 64-bit). Les sources officielles restent intactes, le script ne lit que des copies (autoexec désactivé). Natif : SDNA type/offset/membre, MVert/MEdge direct, MFace triangle/quad avec flag smooth et matériel, MPoly/MLoop direct, arêtes libres et orientées conservées, validation indices. Fixture 2.60 8 vertices / 6 faces, 2.62 386 / 384, 2.57 trois meshes 24/26, 24/18, 42/80. Les faces sont comparées indépendamment de rotations cycliques mais sans inverser le winding, et les arêtes indépendamment de leur ordre.
19/19 EXACT_MATCH (18 Blender +1 native négative checksum), archives et tableaux complets dans mapping/codex_w2_rigs_legacy_report.json (SHA 863ea725782274cafd93042be1275a03294fec6c787076959d0859696b702915). Cas officiel 1.70 big-endian : Blender 5.2.2 refuse explicitement car support supprimé en 5.0. Ce n'est pas assimilé à une comparaison réussie; aucun ancien Blender n'a été exécuté. Les autres versions, UV/attributs/morphs/animations legacy et versioning général ne sont pas certifiés.

```powershell
cargo build --locked -j 2 --target-dir target/codex_w2_rigs -p aether_dna --example codex_w2_overrides --example codex_w2_legacy
cargo test --locked --profile dev -j 2 --target-dir target/codex_w2_rigs -p aether_dna --lib --test wave84_scene
python tests/differential/verify_codex_w2_rigs_dna.py --no-build
python tests/differential/verify_codex_w2_rigs_legacy.py --no-build
```

W2 cumul distinct : 52 mesures conformes (44 Blender + 8 natives ; 37 EXACT_MATCH +15 NUMERICAL_MATCH). 18 tests Rust ciblés/historiques, dont 5 W2 et 13 de non-régression. R1/R2 réexécutions non ajoutées. Les 28 mesures DNA sont de nouvelle portée, pas des versions supplémentaires d'une mesure précédente. Pas d'annonce de parité complète.

## W2 R4 : Track To et actions slottées

Deux exemples --locked compilés RC0 en 6,22 s. Tests animation/rigging --lib + 2 nouvelles suites RC0 (9/9 : 6 nouveaux, 3 historiques, 0 échec/ignoré) en 9,58 s. aether_io --lib --locked profil dev de nouveau RC0, 50/50, 20,22 s ; replay de non-régression distinct, déjà couvert dans le compte A4, ne pas l'additionner au total équipe.

### Track To
Le noyau checked `aether_rigging::constraints::track_to::{TrackAxis,track_to_matrix,track_to_transform}` reproduit le calcul de base orientée de Blender (vectomat, trackto_evaluate) et interpolation rot/scale polaire dans le cas TRS positif sans shear. Nouvelles options : six axes track signés, up axis, target_z_up ou world Z, influence. Entrée invalide (indice, échelle non positive, influence nonfinie/hors bornes) retourne Err. L'ancien appel `apply_constraint(ConstraintSpec::TrackTo)` est conservé infallible, corrige son défaut Blender TRACK_NEGATIVE_Z / UP_Y, retourne inchangé sur erreur non représentable; le code appelant peut utiliser le chemin checked pour ne pas annoncer une mutation fausse. Matrices world-space contre le vrai Blender : 72 configurations distinctes (6 track ×2 up différents ×2 références Z ×3 influences), plus 3 replays de cet entry point legacy sur les mêmes références déjà mesurées. 75/75 NUMERICAL_MATCH, max 5,673713e-7, seuil 3e-5. Les 3 replays ne constituent pas trois configurations supplémentaires. 3 tests Rust (erreurs, axes coïncidents, négatif Z legacy). Rapport SHA 6dfb75ea3bf2e910ee9a280222dcffa24e5958e4285b51ba0428ee012a6a9337. Les autres contraintes, matrices avec shear, échelles négatives et espaces owner/target généraux restent ouverts.

### Action slots et copie anim.version_bone_hide_property
Blender 5.2.2 ne permet pas de 2e ActionLayer ni de 2e KeyframeStrip dans le layer (refus réel RC7), donc le nouveau `aether_animation::codex_w2_slots::SlottedAction` applique ces contraintes sans inventer une capacité multi-layer. Les NLA tracks de R2 sont distincts. Trois objets partagent une action avec un layer, un strip, trois slots opaques distincts, chacun des canaux location indépendants; identité du slot, target kind et cinq valeurs de vecteur mesurées. Les handles sont comparés par unicité, pas leur valeur numérique aléatoire.
Copie checked de FCurve entre actions/slots ou deux slots d'une même action, compatible changement de préfixe `bones[...].hide` → `pose.bones[...].hide`, préserve source, coordonnées/poignées/interpolation, crée réellement layer/strip/keyframe channelbag destination si nécessaire comme anim_utils. La vraie action Blender `bpy.ops.anim.version_bone_hide_property()` a été exécutée deux fois : premier FINISHED crée exactement une FCurve, deuxième FINISHED dans Blender mais contenu inchangé. Le noyau Rust retourne true si insertion réelle, false si destination déjà présente, Err en cas de handle/kind/path invalide avant toute mutation. La preuve porte sur la sémantique du noyau, le routage MCP final reste la responsabilité A6. 20/20 mesures (14 exactes, 6 numériques, max 3,814698e-7) et 3 tests Rust. Rapport SHA 958fa906e6187926b2a1417a268b94c6b32289e8a441713cfa8f9fe246b4d9db. FCurve modifiers/samplers et tous les types d'ID non certifiés.

```powershell
cargo build --locked -j 2 --target-dir target/codex_w2_rigs -p aether_rigging -p aether_animation --example codex_w2_track_to --example codex_w2_slots
cargo test --locked --profile dev -j 2 --target-dir target/codex_w2_rigs -p aether_rigging -p aether_animation --lib --test codex_w2_track_to --test codex_w2_slots
cargo test --locked --profile dev -j 2 --target-dir target/codex_w2_rigs -p aether_io --lib
python tests/differential/verify_codex_w2_rigs_track_to.py --no-build
python tests/differential/verify_codex_w2_rigs_slots.py --no-build
```
Total W2 actuel : 147 mesures rapportées distinctes (139 Blender dont 3 replays des mêmes configs d'entry-point, 8 natives ; 51 exactes +96 numériques). 144 configurations/mesures de portée non rejouées en excluant les 3 replays TrackTo. 27 tests Rust ciblés/historiques distincts du lane (11 W2 +16 historiques), 50 historiques IO en replay supplémentaire déjà comptés A4, sans double cumul.

Prévol suivant : iTaSC est effectivement exposé dans Blender 5.2.2 et l'oracle DLS (Animation) a été exécuté sur 4 rigs deux articulations Z-only, limites et branches ± ; résidus environ 9,88e-6, 1,67e-5, 3,17e-4 et 0,9000001 pour une cible inatteignable. Noyau DLS position-task préparé, pas encore appliqué/compilé. Ne pas l'assimiler au moteur iTaSC intégral (SDLS, tasks orientation, cache/simulation, multi-effecteurs restent à étudier).

## W2 R5 : tâche de position IK DLS (qualité, pas équivalence iTaSC)

API `aether_rigging::task_ik::solve` : chaînes articulaires rigides à un axe revolute par joint, objectif de position monde, limites min/max explicites, matrices/couples angulaires/positions et erreur résiduelle/itérations/booléen reached. Calcul natif : Jacobienne colonne axe monde × bras de levier, pseudoinverse amortie Jᵀ(JJᵀ+λ²I)^-1, solve SPD par Cholesky, damping maximum adaptatif à proximité de cible, pas maximal et line search, clamp des limites et arrêt borné. Les entrées invalides (axes nuls, nonrigides, limites invalides, NaN, damping nul, chaîne vide, etc.) sont refusées. Ce noyau n'est pas le port intégral iTaSC. SDLS, caches/steps simulation, multi-effecteurs, tâches d'orientation, traitement des locks/espaces complets restent à traiter.

Véritable Blender 5.2.2 iTaSC, Animation, solver DLS, 500 iterations, précision 1e-5 ; 2 bones Z-only avec limites, branches +/−, proche extension et cible hors portée. Comparaison de **qualité** (seuils fixés avant preuve native), non égalité numérique : max coordonnées joints <=0,002 m, max matrice <=0,003, résidu natif atteignable <=1,1e-7, résidu inatteignable diff <=0,001 m, longueurs exactes/limites préservées, reached correct.
- 4/4 QUALITY_COMPARISON (aucune EXACT_MATCH/NUMERICAL_MATCH ajoutée). Max matrice 0,000663376, max positions 0,000580658, erreur longueur <=2,23e-16 ; aucun état d'accessibilité fictif.
- Cas 0 : résidu Blender 9,87928e-6 / Rust 1,60005e-12, 6 itérations, 0,2566 ms dev.
- Cas 1 : Blender 1,66710e-5 / Rust 9,32987e-14, 7 itérations, 0,0577 ms dev.
- Cas 2 : Blender 3,16540e-4 / Rust 2,34691e-8, 4 itérations, 0,0357 ms dev.
- Cas 3 hors portée : Blender 0,9000001027 / Rust 0,9000000000, reached=false, 235 itérations, 6,7183 ms dev. Pas de comparaison de vitesse Blender vs Rust revendiquée; seul temps du noyau Rust est mesuré.
- Premier build RC0 (12,62 s) et premier oracle qualité 4/4 mais le test Rust 3D indépendant échouait : résidu 7,44295e-7 pour seuil 1e-7. L'algorithme est corrigé en diminuant damping à proximité de convergence, en remplaçant inverse affine générique par Cholesky SPD (Jacobian rank déficient) et en utilisant epsilon relative pour line search ; pas de hausse du seuil. Rebuild RC0 2,60 s, tests 5/5 RC0 en 3,99 s (4 nouveaux, un historique FABRIK déjà compté), rerun 4/4 qualité.
Rapport final SHA 5799bbc74b0bbe7fc5f0b91941ef268a80169807ef52df7d88324657023ff465, premier rapport qualité R1 conservé séparément ; l'échec du test 3D initial est tracé dans ledger.

```powershell
cargo build --locked -j 2 --target-dir target/codex_w2_rigs -p aether_rigging --example codex_w2_task_ik
cargo test --locked --profile dev -j 2 --target-dir target/codex_w2_rigs -p aether_rigging --lib --test codex_w2_task_ik
python tests/differential/verify_codex_w2_rigs_dls.py --no-build
```
W2 : 147 mesures exactes/numériques précédentes (dont 3 replays), +4 comparaisons de qualité DLS, 31 tests Rust ciblés/historiques distincts (15 W2 et 16 de non-régression, replay FABRIK non additionné). 50 tests IO lib historiques déjà comptés A4 restent replay distinct. Scope suivant copy/limit constraints : 316 références Blender indépendantes préparées, pas de mesure native encore.


## W2 R6 : Copy/Limit constraints checked

Le module `aether_rigging::constraints::copy_limits` ajoute des noyaux natifs Rust checked, monde positif TRS fini, influence 0..1. CopyLocation : axes, inversion, offset. CopyScale : axes, uniformisation par moyenne géométrique des axes sélectionnés (volume), puissance, offsets multiplicatif/additif legacy. LimitScale : min/max par axe. LimitDistance : intérieur/extérieur/surface, rayon zéro initialisé à la distance courante et retourné explicitement à persister, pas de téléportation arbitraire. CopyRotation : 6 ordres Euler, modes REPLACE/ADD/BEFORE/AFTER/OFFSET legacy, inversion/mask, sélection Euler compatible (2 candidats), compositions matricielles et interpolation quaternion, retour Mat4 avec position/échelle d'origine. Validation finite/TRS positif et influences. L'ancien ConstraintSpec n'est pas modifié ; aucune liaison persistante MCP n'est revendiquée.

Véritable Blender 5.2.2 d13f752, 316 mesures numériques sur matrices monde 4×4 et rayon effectif le cas échéant : 240 CopyRotation (2 poses dont passage d'angle, 6 ordres ×5 mixes ×2 masks ×2 influences), 48 CopyScale (2 masks, uniform, 3 offsets, 2 powers, 2 influences), 18 LimitDistance, 8 CopyLocation, 2 LimitScale. **316/316 NUMERICAL_MATCH**, max 1,7195302e-6 <= seuil 3e-5 fixé avant native, pire rotation.0.YZX.OFFSET.0.1.0. Rapport SHA 75a55854712d9193c803db438a5e98f844b719b8aa3e6a901b0e611609b3548f, durée 3,844 s. Build --locked RC0 14,48 s ; tests 8/8 RC0 13,10 s (4 nouveaux, 4 historiques replay). Toutes les preuves sont numériques sur matrices/valeurs réelles et pas une comparaison d'implémentations théoriques.

```powershell
cargo build --locked -j 2 --target-dir target/codex_w2_rigs -p aether_rigging --example codex_w2_copy_limits
cargo test --locked --profile dev -j 2 --target-dir target/codex_w2_rigs -p aether_rigging --lib --test codex_w2_copy_limits --test codex_w2_track_to
python tests/differential/verify_codex_w2_rigs_copy_limits.py --no-build
```

W2 cumul : 463 mesures exactes/numériques (51 exactes +412 numériques, 455 Blender dont 3 replays, 8 native). 460 mesures/configurations hors les 3 replays TrackTo. +4 comparaisons de qualité DLS distinctes. Tests Rust 35 distincts (19 W2 +16 historiques), 50 historiques IO en replay déjà comptés A4. LimitRotation, espaces owner/target, shear/negative scale et persistance de contraintes ne sont pas certifiés.

Prochaines tranches déjà préparées mais non appliquées/compilées : R7 USD composition scalar defaults avec véritable PXR Blender; R8 richesse des tangentes FBX source comparée au ufbx épinglé, distincte de la réelle projection LINEAR de Blender; R9 EXR HALF conversions et codecs scanline lossless, sans changer l'ordre legacy déclaré. Aucun résultat native de R7–R9 n'est compté avant leurs liens.


## W2 R7 : composition de valeurs scalaires/defaults USD Crate

Nouveau noyau Rust `aether_io::usdc_composition::scalar::resolve_scalar_defaults` : lit directement les ValueRep USDC (bool, signés/non-signés, réels half/float/double, token/string, vecteurs 2–4 et ValueBlock selon type authored), conserve les valeurs non prises en charge en `Unsupported(type_id)`, ne convertit pas une absence en donnée inventée. Compose les opinions locales des layer stacks avant références, variant-selection sur chemins actifs, refs internes et externes, cible explicite ou defaultPrim, listes explicite (vide compris), prepend/append/delete. Résolution d'assets par callback fourni (aucun accès FS implicite), profondeur externe 8 max et 256 layers total, chaînes internes bornées à 64 + détection cycles. Les listes add/order legacy, payload, inherit/specialize, relocates, active=false, clips/timeSamples et autres arcs non implémentés sont signalés. Composition complète USD/LIVRPS, animation, matrices/arrays généraux, activation et instances non certifiés. Documentation format consultée : [OpenUSD crateDataTypes](https://github.com/PixarAnimationStudios/OpenUSD/blob/release/pxr/usd/sdf/crateDataTypes.h), [crateValueInliners](https://github.com/PixarAnimationStudios/OpenUSD/blob/release/pxr/usd/sdf/crateValueInliners.h), [SdfListOp](https://openusd.org/release/api/class_sdf_list_op.html).

Oracle indépendant véritable PXR intégré Blender 5.2.2 d13f752 : cinq USDC binaires `root.usdc`, `strong.usdc`, `weak.usdc`, `baseA.usdc`, `baseB.usdc` construits par UsdStage/Sdf (pas réimport du writer Rust). Valeurs `/External.value=7` locale faible sur arc externe, `/External.blocked` ValueBlock→None, sublayer strong/weak et root opinions, cible defaultPrim, suppression A d'une liste weak [A,B], reset explicite empty, référence interne + enfant, choix variante Blue sans Red, int64 1234567890123 et double 0.1234567890123, float3 et token/string/bool. 34 valeurs + chemin set exact, aucun extra/missing. Le corpus négatif simule baseB introuvable (unresolved déclaré et aucun DefaultCopy inventé).

**39/39 EXACT_MATCH** : 35 véritables mesures Blender/PXR (34 values + path-set), 4 gardes natifs distincts (no unresolved, no unsupported arcs dans corpus supporté, missing asset report, aucune fabrication). Max erreur 0, durée 4,0 s ; rapport SHA c677aeb47ec0f62deb7355f088ab95cd93c5e16b8ff10e4a1968b3fba9e83d14. Build --locked RC0 36,46 s. Tests Rust 4/4 RC0 29,47 s (52 filtrés), cas explicit empty, ordre et unicité listes, variantes/path-boundary, bloc/unsupported. Aucun test filtré compté comme réussite.

```powershell
cargo build --locked -j 2 --target-dir target/codex_w2_rigs -p aether_io --example codex_w2_usd_scalar
cargo test --locked --profile dev -j 2 --target-dir target/codex_w2_rigs -p aether_io --lib usdc_composition::scalar
python tests/differential/verify_codex_w2_rigs_usd_scalar.py --no-build
```

W2 cumul : 502 mesures exactes/numériques (90 exactes +412 numériques, 490 Blender/PXR dont 3 replays, 12 natives ; 499 hors replays). +4 comparaisons de qualité DLS distinctes. Tests Rust 39 distincts (23 W2+16 historiques). 50 historiques IO en replay déjà comptés A4. Prochain R8 tangentes FBX source cubic vs projection LINEAR Blender : oracles réellement préparés, aucun résultat natif encore. R9 HALF EXR et lossless scanline, R10 glTF quantification, R11 multi-weight et SLERP vs NLERP, R12 vue map/QI Freestyle préparés hors production ; leurs pré-oracles Blender ne sont pas inclus dans le cumul.


## W2 R8 : tangentes FBX source cubic et projection Blender

Lecture native pure Rust additionnelle `aether_io::fbx_import::clips::read_detailed` : `DetailedCurve` conserve le Curve legacy et KeyAttrDataFloat 4 floats par ligne, décompresse le RLE KeyAttrRefCount avec contrôle alignement nombre de lignes/flags/couverture, refuse zero-run/incohérences/NaN tangent. Poids encodés en deux entiers décimaux fixés dans les bits du float (source FBX), tangentes user/broken, TCB et auto/clamp/progressive/time-independent, génération dx/dy avec intervalles de temps FBX 46,186,158,000 ticks/seconde. `sample_source` Bézier cubic avec résolution du temps monotone et valeurs/poignées conservées ; `sample_linear_projection` chemin distinct pour projections importées ; Curve.sample legacy refuse cubic au lieu de linéariser implicitement. Extrapolation source bornée (clamp), poids temps hors intervalle refusés, pas de claim calcul velocity, couches mélangées ou toutes propriétés FBX.

Le vrai Blender 5.2.2 `fbx_import_anim.cc` force en effet UFBX_INTERPOLATION_CUBIC→LINEAR pour les TRS importés. Par conséquent, deux références indépendantes : C oracle exclusivement de validation, compilé avec gcc -std=c99 -O0 à partir du ufbx upstream vérifié d13f752e3b9c4f8c261cda552b1021f8bcc0382c (ufbx.c SHA 97269f7878e47ada8ee6c6595e491c5957811fb1332bf1ec0d9cd39939c3c0fa, ufbx.h SHA f9e1a5764a6fedb2623cb73acfbfbabe5a63fa5e347ed0de5ec9fff5924b681d ; oracle C SHA 9a976fc9b6ccb214a69dbc95b1f4518a05593d642b177737b8e585716c29810c, exe SHA 7aca0a3030ee13cdea05cf1b74cb728ff4f77e2f28a6e694780dca0eeaf59bf4). Ce C n'est ni linked en production Rust ni substitut. Vrai Blender wm.fbx_import sur le même FBX binaire (3×4 keys à 1/5/11/19 ; 13 sous-frames mesurées). Fixture auteur : X user/broken asymétrique pondéré, Y auto clamp/progressive, Z TCB avec vrai RLE répété. Une incohérence tangent row-count est testée et rejetée précisément.

**11/11 conformes**, 9 NUMERICAL_MATCH et 2 EXACT_MATCH. 6 comparaisons source ufbx (valeurs et handles sur chacune des 3 courbes) max erreur valeurs 1,409e-10 (tol1e-5), poignées 4,904e-10 (tol2e-6). 3 vraies projections Blender LINEAR : max 1,452864e-7 (tol3e-6). Gardes exacts : source cubic significativement différente de linear et malformed attr refusée. Rapport SHA 7baa65d5bcd08057b2458b7e3544513858c620905b1e4cb587ccd32605a13733, durée 3,812 s. Build Rust --locked RC0 25,02 s, oracle C RC0. Le harness vérifie le manifest SHA de l'oracle et du checkout épinglé, y compris au lancement --no-build. Reproduction complète (compile C oracle seulement, jamais production C) :

```powershell
python tests/differential/verify_codex_w2_rigs_fbx_tangents.py
cargo test --locked --profile dev -j 2 --target-dir target/codex_w2_rigs -p aether_io -p aether_rigging --lib --test codex_w2_copy_limits
```

### R8 additif : wrapper checked CopyRotation Transform

Coordonné A6 et root : `copy_rotation_transform` réutilise le noyau R6 `copy_rotation_world`, convertit le 3×3 rotation en XYZ compatible avec owner, singularité numérique 1e-12 seulement pour stockage (ne change pas l'algorithme de mix Blender R6 1e-6), vérifie roundtrip matrix max absolu <=1e-9 et refuse si non représentable. Test Rust ciblé 90 cas (6 ordres ×5 mix ×3 influences), matrice identique et loc/scale intacts. Aucune hypothèse de contexte persistant, routage A6 séparé.

Tests Rust full RC0 67/67 en 25,08 s (61 IO dont 4 nouveaux tangentes, 1 rigging historique, 5 copy_limits dont 1 nouveau wrapper). 5 nouveaux tests ; 62 replays non double-comptés. W2 cumul 513 mesures exactes/numériques (92 exactes +421 numériques ; 493 Blender/PXR dont 3 replays, 6 ufbx source, 14 natives). 510 hors les 3 replays TrackTo. +4 QUALITY DLS distinctes. Tests Rust 44 distincts (28 W2 +16 historiques A5). IO historiques déjà suivis A4 et replays restent explicitement hors double compte. Suite R9 EXR HALF, R10 quantification glTF, R11 multi-weight et SLERP/NLERP, R12 Freestyle, R13 FBX source stack/projection, R14 USD Skel remap/geom bind en drafts non natifs jusqu'à leur lien et différentiels réels.


## W2 R9 : OpenEXR HALF precision et lossless scanline

Correction Rust binaire16 nearest/ties-even (carry, underflow/subnormal, signed zero, inf/NaN) au lieu de troncature et suppression sous-normaux. `export_exr_rgba_f16` legacy garde le contrat source top-down du renderer, `import_exr_rgba_f16` conserve bottom-up Blender image.pixels ; API additionnelle `export_exr_rgba_f16_ordered` / `import_exr_rgba_f16_ordered` avec `ScanlineOrder::TopDown/BottomUp`. Pas de modification renderer/Gemini/MCP. Import HALF RGBA scanline raw/RLE/ZIPS/ZIP : décompression bornée, rows/chunks offsets et spans authentiques (pas d'overlap ou chunks manquants), taille contrôlée. RLE decoder PackBits strict : literal -128 sans overflow, refus overrun/underrun/bytes non consommés au lieu de tronquer. Ancien tinyexr_nrp pure Rust PIZ decoder ré-exercé, pas nouvelle implémentation PIZ prétendue.

Véritable Blender 5.2.2 d13f752, 5 images EXR 48×19 (NONE/RLE/ZIPS/ZIP/PIZ) avec pattern asymétrique, HDR, négatifs, signed-zero/subnormal, valeurs demi-ulp ties, 65504, alpha ; fichier PIZ petit a **raw fallback** (0 blocks compressés). Deuxième PIZ 128×64 avec **2 vrais compressed blocks** (6483 et 4795 octets pour 32768 raw chacun). RLE et ZIPS 19 vrais compressed chunks chacun, ZIP2. Blender save_render HALF RGBA Non-Color/CHANNEL_PACKED, relu par Blender et natif, raw export natif relu par Blender deux ordres explicites. Toutes valeurs complètes exactes, pas moyenne ou échantillonnage partiel. 

**28/28 EXACT_MATCH** sur rapport entier, max0, mais scopes séparés : 16 vraies mesures Blender↔Rust (6 imports × dimensions et valeurs +2 raw exports × dimensions et valeurs), 2 gardes natifs (byte-identical legacy/ordered files et lecture top-down), **10 contrôles fixture-only** (6 auto-check Blender vs référence IEEE binary16 et 4 vérifications compression véritable) non présentés comme comparaison native. Rapport SHA 817f22f6d4bd675b44ce76d94e48d9c98e57e5eb6cef5251750259e719ab5d32 (4412372 bytes), durée 7,359 s. Build --locked RC0 20,33 s. Full aether_io lib RC0 64/64 en 17,80 s (3 nouveaux +61 historiques replays, pas double cumul). Trois nouveaux tests : toutes 65536 patterns HALF (finite/inf sign preserved, NaN class, tie/subnormal/overflow), contrats row order, RLE malformed et signed -128. Rien ne certifie maintenant tout EXR deep/tiled/AOV/DWA/lossy, chanels arbitraires ou autres formats.

```powershell
cargo build --locked -j 2 --target-dir target/codex_w2_rigs -p aether_io --example codex_w2_exr_half
cargo test --locked --profile dev -j 2 --target-dir target/codex_w2_rigs -p aether_io --lib
python tests/differential/verify_codex_w2_rigs_exr_half.py --no-build
```

W2 cumul : **531 mesures native/refs/guards** (110 exactes +421 numériques ; 509 Blender dont 3 entry-point replays, 6 ufbx source,16 natives), +10 fixture-only exactes =541 checks rapportés. 528 mesures native/refs/guards hors 3 replays. +4 DLS QUALITY distincts. Tests Rust 47 distincts (31 W2+16 historiques A5), IO replays déjà suivis par A4/W2. Prochain R10 glTF KHR quantization, R11 multi influences, R12 Freestyle, R13 FBX source stack/projection, R14 USD Skel remap/geom bind, R15 drivers simple grammar, R16 easing plan. Drafts R10–15 ne sont pas preuves natives avant leurs liens.

## Reprise post-W251 — DPX RGB10
Le module public aether_io::dpx_rgb10::DpxRgb10 lit et écrit les codes RGB linéaires 10 bits DPX V2.0 little-endian avec un seul élément, méthode A, sans compression ni remplissage de ligne. L’ordre mémoire commence en bas. Le lecteur rejette les dimensions, tailles, orientations ou profils incompatibles. Aucun gabarit externe pour l’écriture.

Cargo test hors ligne verrouillé aether_io --lib dans target/codex_w2_rigs, 69/69 RC0 dont 3 contrôles DPX. verify_codex_w2_rigs_dpx10.py RC0, trois tailles (3×2, 1×5 et 16×7), trois lectures de fichiers produits par Blender contre les codes d’entrée et trois relectures des exports Rust par Blender contre sa propre lecture. 6 EXACT_MATCH, erreur maximale 0. Le pilote compile le même fichier Rust isolément. io.images reste PARTIAL, sans validation AVIF, JPEG2000, WebP, autres profils DPX ou métadonnées générales. Rejeu EXR HALF --no-build RC0 sur binaire existant, 16 différentiels, 2 gardes et 10 contrôles de référence.

## R10 post-W258 — GLB KHR_mesh_quantization

Le lecteur gltf_import.rs décode les positions quantifiées et leurs morphs, les UV bruts et normalisés, les normales et tangentes normalisées et les couleurs linéaires. Il conserve les codes de couleur en flottants linéaires. La fonction blender_byte_color applique explicitement la projection couleur de Blender pour le contrôle. Le lecteur refuse les extensions obligatoires inconnues, les déclarations obligatoires absentes de extensionsUsed et les types de normales incompatibles.

Validation sur le module de production compilé directement avec rustc en édition 2021 et les rlib locales, sans Cargo simultané. Trois tests Rust réussis, RC0. Le pilote isolé importe ce même fichier sous forme de module local. Le build Cargo intégré reste à contrôler. Vérificateur tests/differential/verify_codex_w2_rigs_gltf_quant.py --no-build avec AETHER_QUANT_EXE pointant sur target/codex_w2_rigs/post258/quant.exe.

Blender 5.2.2 d13f752e3b9c, RC0. Comparaisons Blender 11/11 dont 7 EXACT_MATCH et 4 NUMERICAL_MATCH. Les UV, les morphs et leurs poids, les positions locales, le lissage et les indices de faces et de coins correspondent exactement. Les normales de coins diffèrent de 3,850461e-5 au maximum sous le seuil prévu de 1e-4 pour le stockage des normales personnalisées. Les autres écarts des comparaisons Blender restent sous 1,193e-7. Six contrôles natifs distincts passent, 5 exacts et 1 numérique. Le rapport mapping/codex_w2_rigs_gltf_quant_report.json conserve les empreintes des sources et du binaire.

gltf.extensions reste PARTIAL. La preuve concerne un GLB à un objet et une primitive avec deux couches UV. Les matériaux avancés, les transformations de texture, les lumières ponctuelles et les influences multiples restent hors preuve.
