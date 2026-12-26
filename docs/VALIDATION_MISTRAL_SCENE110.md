# AETHER – Mistral Nano / Astra : scène autonome driver + Geometry Nodes

Référence : Blender 5.2.2 LTS (d13f752e3b9c). Le crash `3221225477` du scénario 110 précédemment exclu est résolu dans ce périmètre.

- Cause : `bNodeTreeInterfaceSocket.description` et `default_attribute_name` étaient partagés entre les deux sockets. Blender libère et sérialise chaque champ séparément (source upstream `node_tree_interface.cc` lignes 716–718, 755–757, 784–788 et 894–896). Quatre références à une allocation, donc exactement trois doublons.
- Régression structurelle avant patch : seulement 7 allocations distinctes sur 10 (échec reproduit hors Blender, sans provoquer le crash à nouveau). Après : 10/10 identités et propriétaire NT exact, brut et Zstd, caractères et identifiants vérifiés.
- Cargo : 11/11 unitaires + 1/1 intégration, 0 échec/avertissement Rust.
- 2/2 variantes complètes brut/Zstd : génération Rust, lecture dans Blender, évaluation driver SUM à 2.25 et 4.0 m (images 1 et 25), Geometry Nodes 3 nœuds/2 liens, 8 sommets, Z de 1.0 à 2.0 m ; sauvegarde, réouverture dans un deuxième processus Blender, relecture Rust. Toutes les valeurs citées exactes, 0 doublon d’adresse, 0 crash. Les signatures avant/après correspondent aux formats. Le seuil 1e-4 du banc antérieur n’est pas modifié.
- Avertissement Blender initial `Library file, loading empty scene` conservé et compté (2 occurrences). La source upstream `blenkernel/intern/blendfile.cc:954–958` le déclenche si `curscreen` ou `curscene` est nul ; `scene_full.rs` renseigne `curscene` et `cur_view_layer` mais pas de `curscreen` pour ces scènes headless. Pas de revendication de parité du workspace UI. Après resauvegarde, avertissement absent. Ce n'est pas un doublon ni un crash, et le contenu/évaluation est confirmé.

Reproduction : `cargo test --locked --offline -j1 --target-dir target/mistral_supervisor/build -p aether_dna --lib --test mistral_scene110_owned_strings`, puis `python tests/differential/verify_mistral_scene110.py`. Le script enregistre les sorties et les codes de retour dans `mapping/mistral_scene110_parity_report.json`. Aucune fixture de production modifiée.

## Empreintes
- `70f5f6e59636bc38e733241a7b5ed2551ad1e203fdca150ea5daea509be8bd41` `crates/aether_dna/src/writer/scene_ext110.rs`
- `29ec7776724aaee87d255d5179d3966b47ef2c823686a573a37bfc256a8734c9` `crates/aether_dna/tests/mistral_scene110_owned_strings.rs`
- `45530b876a7d34957eea3ba27ce1ac90172c8607862818cf359e6545dc03c1ee` `tests/differential/verify_mistral_scene110.py`
- `82c70e7978b566a86cf280b855d8ae3791d8165a2140d685b5335dee0b02e285` `mapping/mistral_scene110_parity_report.json`
- `6ca27e287129fa525481b0bebd6c796b6a9b78f67e6b12af892dd9f64ca1c2b7` `target/mistral_supervisor/scene110_baseline.log`
- `52f51cc2c6f19c7f7be5d28f22b5d5fc8a7da9736cd2cf9aa9c0b21a612ed94b` `target/mistral_supervisor/scene110_after.log`
