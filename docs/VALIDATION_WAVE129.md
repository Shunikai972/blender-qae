# AETHER · Validation de la vague 129

## Mesures et portée

Les 35 vérifications de [verify_wave129.py](../tests/differential/verify_wave129.py) utilisent Blender 5.2.2 LTS, révision `d13f752e3b9c`. [Le rapport](../mapping/wave129_parity_report.json) conserve les valeurs observées. Les contrôles OIDN et OpenEXR par SDK ont leur propre procédure et restent hors du total des comparaisons Blender.

| Critère | Comparaison | Statut |
| --- | --- | --- |
| `scene.transactions_undo` | Déplacement de l’objet supérieur, annulation à 6 m, rétablissement à 2,5 m par `ed.undo` et `ed.redo`. La réouverture restaure les positions des deux objets. Le rollback et la relecture JSON reproduisent les 4 086 octets de sérialisation canonique testés. | PARITY_VERIFIED |
| `io.fbx_ascii_export` | L’importeur `wm.fbx_import` relit un FBX ASCII 7400 avec cinq sommets, cinq arêtes et une face ordonnée de cinq indices. | PARITY_VERIFIED |
| `audio.pcm_wav_lipsync` | Le décodeur Audaspace de Blender relit huit trames PCM16 stéréo à 8 kHz. L’écart RMS maximal vaut 0,00001079, seuil 0,00004. La dernière fenêtre couvre le silence après la fin des données. | PARITY_VERIFIED |
| `bridge.blender_python_adapter` | Un cube biseauté passe de 8 sommets, 12 arêtes et 6 faces à 24 sommets, 48 arêtes et 26 faces. Les coordonnées et indices sont comparés après réouverture indépendante. Le pont reste un composant Python facultatif. | PARITY_VERIFIED |
| `core.persistent_ids` | Allocation déterministe, conservation des identifiants dans des propriétés personnalisées après renommage et relecture, prochaine allocation unique. | TESTED |
| `geometry.ir` | Huit sélections sur deux objets, surface de 88 m² et volume de 48 m³. Les filtres de position utilisent le repère monde, le milieu des arêtes ou le centre des faces. Le terme `region` suit l’axe dominant de la normale. Les requêtes temporelles FIND sans échantillonnage sont refusées. | TESTED |
| `semantics.scene_graph` | Comparaison de la relation verticale puis de l’intersection par BVH. Les rôles déclarés et estimés sont conservés. Une estimation ajoutée via le graphe garde une confiance strictement inférieure à 1. | TESTED |
| `compat.bpy_safe_parser` | L’appel déclaratif de création d’un cube donne le même centre et les mêmes dimensions que Blender. Le parseur rejette les arguments dupliqués, les littéraux incorrects et les séquences imbriquées au-delà de 32 niveaux. | TESTED |
| `mcp.server_stdio_http` | Deux serveurs réellement lancés, négociation, notification, pagination des 128 outils, découverte, création, mesure et lecture de la ressource de scène. | TESTED |
| `ui.ai_supervision_panel` | Noms échappés, positions, dimensions, géométrie source et évaluée des deux objets et relation dans le HTML. | TESTED |

Les six derniers critères correspondent à des contrats propres à AETHER. Blender fournit des données de contrôle pour ces tests. La cartographie garde également les 34 grands sous-systèmes en `TESTED`.

## Rendu et images

- **Vulkan et Cycles** — 25 matériaux sur une grille 5 × 5. Chaque nœud alimente une émission. Comparaison des pixels centraux du rendu Vulkan RGB8 avec le fichier EXR 32 bits de Cycles. Écart maximal par canal de 0,001961 pour un seuil de 1/255 + 0,000001. Le test couvre des opérations scalaires et quatre transformations de couleur. Les modèles de diffusion et de volume restent à comparer.
- **OIDN** — L’API `denoise_hdr_rgb` accepte des plans RGB linéaires fournis par l’appelant. Sur une image 96 × 96 avec une zone à 4, l’erreur quadratique moyenne sur le canal rouge passe de 0,172093 à 0,005699 sans guide, 0,004465 avec l’albédo et 0,001966 avec albédo et normales. Le chemin sRGB conserve l’alpha. La génération automatique de ces plans depuis le rendu Vulkan reste à intégrer.
- **OpenEXR** — `import_exr_tiled_levels(bytes, lx, ly)` lit indépendamment les deux axes. Les fichiers de contrôle de 19 × 11 pixels proviennent du SDK OpenEXR fourni avec les dépendances de Blender. Les tuiles ZIP de 8 × 4 pixels testent les bords partiels, les deux modes d’arrondi et l’ordre des niveaux. Les fichiers deep multiparties et les canaux deep sous-échantillonnés restent à étendre.

## Fichiers concernés

- Cargo et scène de contrôle — `Cargo.toml`, `Cargo.lock`, `crates/aether_cli/Cargo.toml`, `crates/aether_cli/examples/wave129.rs`.
- Calcul, formats et validation — `crates/aether_geometry/src/{lib,ir}.rs`, `crates/aether_mcp/src/{lib,ir_selection,bridge}.rs`, `crates/aether_{audio,semantics,python}/src/lib.rs`, `crates/aether_io/src/{lib,exr_tiled}.rs`, `crates/aether_io/examples/ripmap129.rs`.
- Rendu — `crates/aether_render/Cargo.toml`, `crates/aether_render/src/oidn.rs`, `crates/aether_render/examples/{verify_oidn,shader129}.rs`, `tools/oidn_filter.cpp`.
- Comparaisons — `tests/differential/{verify_wave129,mcp_transport,shader129}.py`, `tests/differential/ripmap129.cpp`, `tools/check_ripmap.ps1`.
- Inventaire — `tools/aether_mapper.py`, `tools/decompose_subsystems.py`, rapports, matrices et inventaires sous `mapping/`, documentation générée et fichiers de suivi à la racine.

## Reproduction sous Windows

Exécuter depuis la racine du dépôt avec Cargo, Python et les dépendances Windows locales de la vague 128. Les tests de rendu requièrent Vulkan. Les commandes ci-dessous ont renvoyé le code 0 sur la machine de validation.

| Commande | Résultat |
| --- | --- |
| `python tools/check_blender_build.py` | 5 135 unités de compilation, 1 276 fichiers LFS, exécutable local vérifié |
| `cargo test --workspace --quiet` | 163/163, aucun avertissement |
| `cargo test --workspace --all-features --quiet` | 170/170, aucun avertissement |
| `cargo run --bin aether --quiet -- demo` | 18 étapes |
| `cargo build -p aether_cli --bin aether --features vulkan --quiet` | Exécutable Vulkan |
| `python tests/verify_viewport.py` | Navigation, sélection, réinitialisation déterministe et trois refus |
| `target/debug/aether.exe inspect-blend tests/ref_cube_522.blend` | Lecture native |
| `powershell.exe -NoProfile -ExecutionPolicy Bypass -File tools/build_oidn.ps1` | Utilitaire CPU construit localement |
| `cargo run -p aether_render --quiet --example verify_oidn` | sRGB et trois configurations HDR |
| `powershell.exe -NoProfile -ExecutionPolicy Bypass -File tools/check_ripmap.ps1` | 50 niveaux et 1 585 pixels vérifiés |
| `python tests/differential/verify_wave129.py` | 35/35, dont 25 comparaisons à Cycles |
| `python tools/audit_operators.py` et `python tools/audit_nodes.py` | 2 499 opérateurs et 564 classes de nœuds |
| `python tools/aether_mapper.py`, `python tools/generate_matrices.py` et `python tools/decompose_subsystems.py` | Inventaires et matrices actualisés |

La seconde exécution des sondes avec le Blender construit dans `target/blender522/install` a confirmé les 35 résultats. Cette vérification complémentaire ne double pas le nombre de cas. Les bilans des vagues antérieures sont tirés des rapports existants. La suite intégrale de tests amont de Blender reste hors du périmètre validé.
