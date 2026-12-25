# W2: opérateurs, édition et contexte réel (A6)

Référence Blender 5.2.2 LTS d13f752e3b9c. Périmètres définis dans CODEX_GEMINI_COORDINATION_W2.md. Aucun fichier de rendu/viewport Gemini ni source upstream modifié.

## Inventaires et vérité fonctionnelle

- mapping/codex_w2_operators_ledger.json : exactement les **299** IDs ouverts au R2 (239 refus, 60 non routés), chacun avec identifiant RNA, paramètres/défauts/enum, source statique si inventoriée, catégorie, contexte nécessaire, preuve et prochaine expérience. CONTEXT_REQUIRED décrit une lacune à résoudre et non une clôture. Les 14 opérations réordonnant les items des zones/nœuds attendent de vraies collections ordonnées à identifiants persistants confirmées manquantes par A3.
- mapping/codex_w2_declared_operator_audit.json : les 2 190 IDs R2 qui n'avaient pas de preuve indépendante dans ce lot. Quatre nouveaux constats statiques de non-mutation (object.select_all, object.hide_view_set, node.select_all, sequencer.select_all) ; les autres restent UNTESTED, pas déclarés défaillants par défaut. Les tests Wave97 de sélection ne contrôlaient que le nombre d'éléments et pas la sélection elle-même.
- Travailler par tranches, ne promouvoir une déclaration opérateur qu'après référence Blender et mutation native exercée. L'ancien audit R2 avec son dénominateur est conservé intact.

## Tranche VSE simple, sans fichiers media externes

Sources officielles : editors/space_sequencer/sequencer_ops.cc (duplicate_move/duplicate_move_linked : duplicate suivi de transform.seq_slide), sequencer_edit.cc (duplicate), sequencer_select.cc (select_handles, select_all et voisinage exact); RNA des strips dans makesrna/intern/rna_sequencer.cc.
Sources Rust : aether_sequencer/src/modal_w2.rs, aether_mcp/src/ops_codex_w2_timeline.rs.

Les macros sequencer.duplicate_move et sequencer.duplicate_move_linked prennent une translation explicite via TRANSFORM_OT_seq_slide.value [delta_frames, delta_channels], sélection stockée ou noms explicites, et refusent collision, durée/canal invalides, noms ambigus, strips verrouillés, métas, données médias/effects non représentées, paramètres inconnus et retiming/modifiers connexes. Le sous-ensemble ColorStrip simple est réel : copie de toute sa donnée connue (source_ref, alpha, flags, durée), translation et sélection unique des nouvelles copies. Les couleurs littérales du fixture sont encodées comme source_ref "color:0.25,0.5,0.75"; cette représentation n'atteste pas du rendu de pixels VSE. Le cas linked ne partage pas un ID de données absent de ColorStrip; pas de promesse de duplication média liée.

Historique local VSE atomique avec ed.undo/ed.redo paramètre editor=SEQUENCER, snapshots bornés, refus historique périmé après modification non enregistrée, et restauration des deux représentations historiques de sélection. Aucun undo global de Blender en live UI revendiqué.

Référence reproductible : changer une zone Blender en SEQUENCE_EDITOR et utiliser temp_override(area=...,region=WINDOW,sequencer_scene=scene) ; appel du vrai opérateur macro en mode background. Sept cas de duplication ont effectivement fini, y compris déplacement négatif, sélection multiple, collision évitée, suffixes numériques. Six cas de sélection de poignées (six modes RNA) ont aussi fini dans Blender. Comparer les noms/positions/durées/canaux, flags de sélection et les données de source, pas simplement le nombre de strips.

La sonde Clip Editor utilise une PNG synthétique. Poll des trois gestures true mais les projections View2D renvoient INT_MIN pour tous les endpoints, même après view_all FINISHED. Ce n'est pas une preuve de sélection. Garder CONTEXT_REQUIRED jusqu'à une région initialisée ou un oracle équivalent. La sélection des pistes doit tenir compte des flags hidden/disabled, de l'actif, du frame du clip, de la transformation de région et des plane tracks.

## RNA explicite (intégration A2/A6) et PCM

Module aether_mcp/src/ops_codex_w2_rna.rs préparé : rna.bound_get / rna.bound_set_batch sur cibles Object, Scene, BevelModifier explicites, RnaRuntime<Scene> d'A2 et transactions. Aucune exécution arbitraire, accès fichiers ou accès à des types non liés. Oracles Blender positifs : vecteurs transform et float32 non binaire, clamp Bevel width/segments, frame_current préservant subframe. Le changement de propriétés est atomique, ne prétend pas faire un recalcul complet du depsgraph.

aether_audio/src/pcm_w2.rs : lecture RIFF/WAVE PCM8/16/24/32 et IEEE float32 avec bornes de rate/channels/taille, vérification chunks/padding/block-align, rejet de troncatures, extension GUID/valid bits, absence d'accès aux fichiers dans le noyau. Les tests aud.Sound.file de Blender utilisent uniquement WAV silencieux synthétiques (5 formats × mono/stéréo), 17 frames, zéro amplitude. Ce sont des preuves de décodage de silence et métadonnées seulement, aucune musique, aucun test de production d'audio non nul ni de périphérique. FFmpeg vidéo, resampling, mixer et vrais médias restent à traiter.

Les tests natifs noyau ciblés ont déjà réussi : PCM 2/2 (un test legacy filtré volontairement), Sequencer 3/3 (un test legacy filtré volontairement). Les preuves d'intégration et les résultats des tranches suivantes sont consignés ci-dessous.

## Commandes de reprise (bootstrap PowerShell établi)

- cargo test -p aether_audio --lib --target-dir target/codex_w2_operators pcm_w2
- cargo test -p aether_sequencer --lib --target-dir target/codex_w2_operators modal_w2
- cargo test -p aether_mcp --test codex_w2_operators --target-dir target/codex_w2_operators
- python tests/differential/verify_codex_w2_operators.py (avant promotion : --pre-promotion et --first-slice)
- python tests/differential/verify_codex_w2_rna_mcp.py
- python tests/differential/verify_codex_w2_pcm.py

Les derniers scripts réemploient le même exemple Rust codex_w2_operators au profil test. --reference-only lance les sondes Blender authentiques sans Cargo et sans inventer de résultat Rust. Ne pas additionner ces références seules aux résultats différentiels.



## Validation intégrée R3 (sources gelées)
- Tests Rust ciblés : **16 uniques** (11 MCP après deuxième intégration, 3 cœur Sequencer W2, 2 PCM W2) ; 0 échec, 0 ignoré. Les deux tests historiques media volontairement filtrés ne sont pas inclus. Cargo test MCP et lien exemple RC0.
- **56 cas différentiels exacts**, aucun échec : 18 VSE, 5 RNA MCP, 10 PCM silence, 19 object/node/hide/reveal, 4 clip.track_settings_to_track. Les cinq bancs RC0 ont utilisé le même exemple précompilé (SHA-256 commence par 7d6805cf64de). Les anciens 33 sont rejoués dans ce total, pas additionnés deux fois.
- W2 VSE contient désormais 7 cas de duplication/déplacement, 6 modes de sélection des poignées et 5 SELECT/DESELECT/INVERT/TOGGLE du vrai état de sélection. Les gestes de souris, médias complexes et collision shuffling restent non prouvés.
- Les opérateurs déclarés object.select_all, object.hide_view_set, object.hide_view_clear, node.select_all et sequencer.select_all sont corrigés et prouvés dans leur sous-ensemble explicite. Avant : la sélection globale ne mutait parfois qu'un compteur. Après : vrais IDs sélectionnés par arbre ou scène, visibilité temporaire, synchronisation des deux ensembles de sélection et undo/redo borné. Les états Blender CANCELLED/PASS_THROUGH n'engendrent pas une mutation ou histoire factice. Nœuds : arbre épinglé, pas de claim socket/ordre dessiné.
- Le nouvel opérateur clip.track_settings_to_track transfère les 12 réglages RNA et trois paramètres de fenêtre (pattern_corners/search_min/search_max) du point actif au point correspondant des pistes sélectionnées. Respecte marker exact=False (recherche BKE, pas interpolation), ne change ni positions ni cadres des autres markers, préserve sélection, refuse source inactive/manquante, undo/redo local. Quatre références exactes (frame exact, recherche nearest, 2 cibles sélectionnées, source seule/no-op). Le label reste UNSUPPORTED jusqu'à promotion contrôlée après le snapshot et nouvelle preuve de describe ; aucune promesse de tracking vidéo réel.
- Contexte viewport : un test isolé Blender RegionView3D.update a produit access violation 0xc0000005 dans GPU_matrix_ortho_set. Il n'est pas réessayé. Box utilise GPU hits, circle/lasso en mode objet exigent une vraie projection validée ; 3 IDs conservés CONTEXT_REQUIRED, coordination Gemini nécessaire.
- Promotion statique et preuve de description réelle de trois routes VSE : CLI installé interrogé exclusivement en lecture seule par 2 499 messages MCP operator.describe (aucune execute) ; 2 203 IMPLEMENTED, 236 UNSUPPORTED, 60 DISCOVERED, 2 439 routes dont refus. SHA-256 du binaire CLI f11b88a9d1f3f2e1a6859b2f2ef2f342dccf75bfb1a545f718c326f1cd17aed5, avant/après identique ; cet exécutable recompilé par la lane Gemini n'est pas le binaire du banc différentiel W2. mapping/codex_w2_live_operator_audit.json. Ne pas transformer ce comptage de déclarations en couverture.
- Ledger des 299 restes R2 : 4 PARTIAL avec comparaison exacte locale (trois routes promues et un clip prouvé en pré-promotion), 72 UNTESTED, 223 CONTEXT_REQUIRED. Sous-liste R2 des 2 190 anciennes déclarations non vérifiées ici : 5 PARTIAL avec nouvelle preuve locale, 2 185 UNTESTED. Aucune parité globale annoncée.

Rapports actualisés : mapping/codex_w2_operators_parity_report.json (18), mapping/codex_w2_rna_mcp_parity_report.json (5), mapping/codex_w2_pcm_parity_report.json (10), mapping/codex_w2_selection_parity_report.json (19), mapping/codex_w2_clip_parity_report.json (4). Tests relançables au moyen des scripts éponymes sous tests/differential ; --existing-binary évite un lien et --pre-promotion est réservé à clip jusqu'à la modification contrôlée du registre.
