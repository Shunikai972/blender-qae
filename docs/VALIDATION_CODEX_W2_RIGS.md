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
