# Bloc A — scènes autonomes : contraintes, NLA et Grease Pencil

Contrôles headless du 26 décembre 2026. Le générateur Rust construit des fichiers sans modèle ; Blender 5.2.2 LTS `d13f752e3b9c` les ouvre et les resauvegarde, puis un autre processus Blender rouvre chaque résultat. Les variantes brutes et Zstd sont distinguées par leur signature de fichier. Lorsqu'il est invoqué sur les deux resauvegardes de la scène 101, le lecteur Rust y contrôle seulement géométrie présente et noms de l'armature et de l'action. Le banc ne démontre pas la reconstruction de ces animations dans un moteur autonome.

### Avant correctif : 40/44 comparaisons exactes

Le [rapport initial des exemples Rust compilés précédemment](../mapping/codex_full_advanced_parity_report.json) contient les entrées, valeurs attendues, valeurs lues et empreintes des deux exécutables. Aucun seuil n'a été changé.

- **Contraintes et pose** : la contrainte `LIMIT_LOCATION` de Hero, son influence, ses limites X/Z, les coordonnées mondiales résultantes aux images 1 et 11 et la rotation X de l'os Arm concordent, avant et après sauvegarde, brut et Zstd.
- **NLA** : la piste, la strip, l'action, les bornes, la répétition et la valeur d'influence *stockée* sont justes. Mais isoler la strip (retirer l'action active superposée, réinitialiser X) révèle un problème d'*évaluation* : à l'image 6 pour une influence demandée de 0,5, le fichier AETHER donne X=4, contre X=2 si la même influence est explicitement activée dans Blender. Les quatre variantes échouent sur ce même critère. 
- **Grease Pencil v3** : un layer, une image, un trait de quatre points. Type d'objet, numéro d'image, nombre de traits/points, positions et rayons float32 correspondent exactement sur les quatre lectures. Les couleurs, matériaux, animations multi-images et tous les autres attributs ne sont pas couverts.
- **Zstd** : ouverture des deux fichiers AETHER enveloppés en Zstd et des fichiers Zstd réécrits par Blender. Il s'agit de fichiers valides et lisibles, pas d'une comparaison de taux de compression ou d'un encodage identique.

### Motif du correctif NLA

`crates/aether_dna/src/writer/scene_ext101.rs` renseigne maintenant le drapeau `NLASTRIP_FLAG_USR_INFLUENCE` lorsqu'une influence explicite diffère de 1. Sans ce drapeau, Blender peut réévaluer la strip comme si l'influence valait 1 même si le champ contient bien 0,5. Références locales en lecture seule : `DNA_anim_enums.h` (drapeau 1 << 5, entier 32 bits) et `anim_sys.cc` (évaluation de l'influence). Uniquement les strips à influence constante du modèle existant ; cela ne vérifie pas les courbes d'influence animées, la production de pistes multiples, ni les répétitions fractionnaires (le writer a une limite antérieure à 1).

### Scénario distinct non validé : driver et Geometry Nodes combinés

L'exemple historique `scene110` combine un driver SUM, une action sur sa source et un modificateur Geometry Nodes sur un troisième objet. Le banc comportant ce cas s'est interrompu dans Blender. Lors d'une sauvegarde, Blender avait écrit trois fois : `Same identifier (old address) used several times for a same ID, skipping this block to avoid critical corruption of the Blender file.` Ce scénario est **en échec, exclu du banc ci-dessous, non retenté**, et n'est pas compté dans les 44 comparaisons. Aucun des trois éléments n'a été identifié isolément comme cause. Ne pas confondre avec la correction, mesurée séparément, de la relecture Rust des adresses DATA réutilisées entre deux meshes.

### Reproduire le banc ciblé (sans le scénario exclu)

À la racine AETHER, après libération des anciens travaux Cargo :

```powershell
cargo build --offline --locked -j1 --target-dir target/codex_io_dna -p aether_dna --example scene101 --example scene116
python tests/differential/verify_codex_full_advanced.py
```

Le test utilise `--background --factory-startup --threads 1 --python-exit-code 1 --python`, un répertoire temporaire sous `tests/` puis le nettoie en sortie. `--bin-dir` et `--report` permettent de distinguer explicitement deux compilations.

### Après correctif : 44/44 exactes

Le [rapport après correction](../mapping/codex_full_advanced_after_report.json) réexécute les 44 comparaisons, avec les mêmes valeurs et sans tolérance ajoutée. X=2 à l'image 6 pour l'influence 0,5 dans les quatre cas. Le contrôle par RNA Blender retourne également 2. Les étapes sont indépendantes : huit démarrages de Blender, données et script temporaires nettoyés ; les deux resauvegardes de la scène 101 sont relues par le générateur Rust. `scene101.rs` a été lié avec `rustc -Dwarnings` à la bibliothèque reconstruite par Cargo après le correctif (`target/codex_io_dna/codex_check_nla_20261226/codex_inputs_cargo_link.json` sur ce poste). Pour la scène GP indépendante, ce contrôle a réutilisé le même exécutable préexistant qu'avant correction. Aucun résultat de la scène mixte 110 n'est inclus.

**Confirmation finale par Cargo.** Les exemples 101 et 116 ont tous deux été reconstruits dans `target/codex_io_dna` par Cargo hors ligne avec le lockfile et `-j1`, en même temps que `codex_full_ids`. Avec ces deux exécutables du projet et le script normal, les [44 comparaisons sont de nouveau exactes](../mapping/codex_full_advanced_cargo_report.json), sans binaire hérité. C'est une répétition du même banc, pas 44 mesures supplémentaires. Les deux bibliothèques totalisent par ailleurs 94/94 tests unitaires après les correctifs (11 DNA, 83 IO). Le cas mixte 110 reste en échec.
