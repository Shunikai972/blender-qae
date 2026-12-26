# Bloc A — identifiants SDNA et géométrie après resauvegarde

Vérifié le 26 décembre 2026 avec Blender 5.2.2 LTS, build `d13f752e3b9c`. Le parcours testé est **AETHER Rust → ouverture Blender → enregistrement compressé par Blender → lecture AETHER Rust**. Une réussite ne certifie pas tous les types et toutes les versions de .blend.

## Deux défauts distincts

1. **Noms de datablocks.** Le writer de scène complète utilisait une limite historique de 63 octets. Il déduit maintenant la largeur du champ du SDNA embarqué (`ID.name[258]`, dans `upstream/blender/source/blender/makesdna/DNA_ID.h`) : le préfixe du type et le NUL final laissent 255 octets pour le nom UTF-8. Il refuse un nom vide, un NUL interne et un dépassement au lieu de tronquer. Cela concerne les noms d'ID de ce writer, pas les champs de noms des modificateurs, des os ou les templates historiques.
2. **Géométrie empruntée au mauvais mesh.** Blender relit correctement Hero (cube de côté 2 m) et Tile (1 m) après sauvegarde. Avant correction, AETHER donnait à Hero le premier sommet de Tile : (-0,5 ; -0,5 ; -0,5) au lieu de (-1 ; -1 ; -1). Le même défaut a été reproduit sur une sauvegarde non compressée. Cinq anciennes adresses DATA y étaient réutilisées entre les deux blocs ME. Le nouveau lecteur résout les données du mesh moderne dans la séquence de DATA de son propriétaire, puis n'accepte un DATA extérieur que si son adresse n'est pas ambiguë. Cela s'applique au stockage d'attributs, aux offsets des faces et aux données de déformation consultés sur ce chemin.

## Résultats effectivement mesurés

| Contrôle | Résultat et critère |
| --- | --- |
| Régression Hero/Tile | Avant : erreur 0,5 m sur une coordonnée. Après : écart 0 sur les valeurs de scène vérifiées ; tolérance 0. |
| Scène d'origine | Dans Blender : hiérarchie, rig à trois os, valeur d'action à l'image 11, deux matériaux et affectation, UV, poids 0,25 et 0,75, shape key, modificateur et monde. Après sauvegarde, le lecteur Rust vérifie le sous-ensemble déclaré dans `codex_scene.rs` ; il ne réévalue pas tout le graphe Blender. |
| ID pleine largeur | Huit ID portant 255 octets chacun (84 caractères CJK + suffixe de trois octets). Deux OB, deux ME, GR, WO, MA et AC. Identités distinctes malgré un préfixe partagé ; géométries, parent, appartenance à la collection, matériau, action et translation X=3 à l'image 1 vérifiés. Les huit noms sont contrôlés par Rust avant et après Blender. |
| Entrées refusées | Nom vide, NUL interne, 256 octets, pour Object et Collection : 6 rejets vérifiés. |
| Image, même exécution | PNG 16 bits Adam7 : erreur absolue maximale 2,97546e-8 ; TIFF RGB(A) 8 bits brut et Deflate : 7,43305e-8. Tolérance inchangée 1,2e-7, dimensions 13 × 9. L'exemple image est le binaire antérieur conservé à l'identique ; les deux exemples de scène Rust ont été recompilés pour ce contrôle. |

Preuves : [échec initial](../mapping/codex_mesh_scope_baseline.json), [scène et images](../mapping/codex_io_dna_parity_report.json), [ID](../mapping/codex_full_ids_parity_report.json). Les deux scripts ont renvoyé 0 ; données et scripts temporaires supprimés. Blender a signalé `Library file, loading empty scene` (aucun écran d'interface sauvegardé) : les assertions ont bien été effectuées sur les scènes et datablocks nommés, mais **l'ouverture avec restauration d'une interface de production n'est pas validée**.

## Reproduire sur ce poste

À la racine AETHER, avec l'environnement de développement Windows hors ligne configuré. Le premier bloc est la voie Cargo normale ; ne pas le lancer en concurrence avec un ancien Cargo sur la même cible.

```powershell
cargo test --locked --offline -j1 --target-dir target/codex_io_dna -p aether_dna -p aether_io --lib
cargo build --locked --offline -j1 --target-dir target/codex_io_dna -p aether_dna --example codex_scene --example codex_full_ids
cargo build --locked --offline -j1 --target-dir target/codex_io_dna -p aether_io --example codex_png
python tests/differential/verify_codex_io_dna.py
python tests/differential/verify_codex_full_ids.py
```

Lors du contrôle ci-dessus, trois travaux Cargo antérieurs occupaient toujours la cible. Nous avons compilé et lié, avec `rustc -Dwarnings`, la bibliothèque complète `aether_dna` et les sources Cargo réelles des deux exemples, en réutilisant les dépendances disponibles localement. Les sources et dépendances directes de cette compilation ont été contrôlées par SHA-256 avant et après. Le helper et le manifeste locaux sont dans `target/codex_io_dna/codex_check_ids_20261225/` ; aucun verdict de test Cargo après modification n'est déduit de cette compilation.

```powershell
$b = 'target/codex_io_dna/codex_check_ids_20261225'
python tests/differential/verify_codex_io_dna.py --bin-dir $b
python tests/differential/verify_codex_full_ids.py --exe "$b/codex_full_ids.exe"
```

Les deux scripts invoquent Blender avec `--background --factory-startup --python-exit-code 1 --python`. Le corpus ne prouve ni la compatibilité des vieux templates, ni la migration sémantique de toutes les versions, ni la résolution de pointeurs pour tous les types de Blender. Les adresses anciennes ne sont pas garanties identiques entre deux fichiers.

**Contrôle ultérieur avec les points d'entrée Cargo du projet.** Une fois les deux exemples officiels construits par les travaux Cargo initiaux, le test standard `python tests/differential/verify_codex_io_dna.py` a été exécuté sans option. Scène exacte et mêmes écarts PNG/TIFF. SHA-256 des exécutables Cargo : `codex_scene.exe` = `53182a602d5ae58320f535d7082fb1c33c967199bddced69e641b54f169044ea` ; `codex_png.exe` = `df45a101a8d3a688e2d1fdb4561dbd57e1d4ac026dad72308a4cf427710f1072`. Ceci complète la première mesure en compilation isolée ; cela ne change pas le périmètre des assertions.

**Validation finale Cargo.** Les trois exemples `codex_full_ids`, `scene101` et `scene116` ont enfin été reconstruits via Cargo hors ligne, avec le lockfile et `-j1` (2 min 07 s). Le script ID a ensuite été relancé sans `--exe` : succès, huit ID exacts. La suite de bibliothèques postérieure aux correctifs compte 11/11 tests `aether_dna` et 83/83 `aether_io` (94/94 ; `target/codex_io_dna/codex_tests_final.log` sur ce poste). La [vérification NLA/GP de la même compilation Cargo](VALIDATION_CODEX_FULL_ADVANCED.md) est distincte.
