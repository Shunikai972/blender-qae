# AETHER – validation pré-intégration des dictionnaires bpy et du SDF

Les sources principales restent inchangées pendant la compilation du workspace par Gemini. Les patches préparés par Nano ont été revus par Astra, installés dans des copies isolées sous `target/mistral_supervisor` et compilés réellement avec Rust, hors ligne, en `-j1` et sans nouvelle dépendance.

## Dictionnaires littéraux bpy

**8/8 tests passent** dans `shadow_bpy_review`, avec le code exact du candidat (SHA du manifeste `a23435a102f5f0795fe18e73f73cc5517ec1bb3a0b490c8d7534910a99a60075`). Dictionnaires imbriqués à clés chaîne, macros `loopcut_slide`, Unicode et dictionnaires vides. Refus des clés dupliquées et non-chaînes, set/comprehension/unpacking, profondeur/taille, mots-clés invalides. Le runtime conserve l’autorisation explicite des callbacks, le refus par défaut et le rollback atomique. Test du chemin réel `execute` et des plans typés, aucune exécution Python arbitraire.

## SDF et ambiguïté des intersections

**25/25 tests passent** dans `shadow_sdf_review`, candidat `0c913f108926cabc32f9a608d2cc4e8995ee561a7aaf23b4d4f701eacbf6c911`. Les points sur une face/arête/sommet ou à proximité du seuil numérique ne reçoivent plus un signe arbitraire; distance non signée conservée. Un rayon rasant ou un vote contradictoire ne constitue pas un résultat certain. Vérifications de cube fermé, ouvert, très petit, distance non nulle près de la surface et entrée non finie. Pas de preuve générale d'absence d'auto-intersections.

Ces tests pré-intégration comprennent des tests existants. Ne pas additionner 33 à un bilan de tests distincts du workspace. Les deux candidats restent à appliquer puis retester sur les crates réelles une fois la compilation concurrente terminée.

## Journaux
- `a2774b9942274e259c659c6592a8f086c6c6166e2f77c3cf367e3f5d0a93f64e` `target/mistral_supervisor/bpy_dict_shadow.log`
- `4a617ffba7225c462b386753735c84dcec387ad28309da7e8772cbf55fa8a3cf` `target/mistral_supervisor/sdf_ambiguity_shadow.log`
