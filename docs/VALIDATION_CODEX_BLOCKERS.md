# Blocages et dépendances observés sur ce poste

Diagnostic local sans installation ni modification des sources officielles. Depuis la racine AETHER et avec le PATH de la mission, reproduire par les commandes suivantes.

```powershell
git -C upstream/blender rev-parse HEAD
cargo build --offline --release -j 2 --target-dir target/codex_core_ui -p aether_scene --example codex_benchmark
python tests/differential/verify_codex_core_ui.py
python tests/differential/verify_codex_blockers.py
```

Le premier script sonde Blender 5.2.2 LTS (hash d13f752e3b9c), son RNA, les répertoires standard du SDK et de MSVC et les exécutables du PATH. Le second teste les fichiers du SDK Blender et compile un shader minimal dans tests/ avec un PATH local au processus. Voir mapping/codex_environment.json et mapping/codex_devlibs.json pour les chemins, tailles, options et sorties. Le commit des sources est d13f752e3b9c4f8c261cda552b1021f8bcc0382c.

| Domaine | Preuve et portée | État côté moteur |
|---|---|---|
| Blender C++ Windows | CMake, GCC, Clang et lib/windows_x64 présents. cl introuvable sur PATH, aucun cl.exe x64 ni Windows.h du SDK dans les emplacements sondés. | BLOCKED pour la chaîne MSVC standard. Aucune compilation complète revendiquée. Un SDK hors emplacements standard reste possible. |
| OSL | cycles_osl activé, oslcomp.dll et oslexec.dll livrés, osl/bin/oslc.exe hors PATH. Compilation réussie, code 0, 574 octets. | Compilateur disponible. Exécution ShaderNodeScript autonome BLOCKED, contexte de shading manquant. |
| OIDN | OpenImageDenoise.dll, core et modules CPU/CUDA/HIP/SYCL présents, bibliothèque d'import de 17 852 octets. | Intégration native BLOCKED. La disponibilité des périphériques et la qualité du filtre Rust restent indépendantes de cette détection. |
| OpenVDB et Blosc | openvdb activé, openvdb.dll et openvdb.lib. Aucune DLL autonome Blosc identifiée dans Blender. | Lecture Rust spécialisée via aether_io, dont blosc_decompress. Pas de garantie pour tous les codecs ou types de grilles. |
| OCIO | opencolorio activé, opencolorio_2_5.dll et OpenColorIO.lib. | Configuration complète, vues et AgX non validés en Rust. |
| FFmpeg | codec_ffmpeg activé, avcodec-62.dll et FFmpeg 9.1 sur PATH. | Backend vidéo équivalent en Rust BLOCKED. |
| AVIF, JPEG2000, WebP | RNA expose les trois formats. image_openjpeg et image_webp activés, openjp2.lib et libwebp.lib présents. ffmpeg -hide_banner -decoders liste libdav1d, jpeg2000 et webp. | BLOCKED pour les codecs Rust complets. La présence d'un décodeur AV1 ne prouve pas la prise en charge du conteneur AVIF. |

## Périmètre du pont lu sans modification

Le dictionnaire COMMANDS de blender_adapter/aether_bridge.py expose deux commandes. Pour create_demo_cube_bevel, la création du cube et le biseau sont réalisables dans le moteur via mesh.create et modifier.add, avec la topologie éditable dans aether_bmesh. La sauvegarde de scènes prises en charge passe par aether_dna::writer, avec des restrictions documentées au bloc A. Aucune équivalence générale avec bpy.ops.wm.save_as_mainfile n'est déduite de ce cas.

Pour inspect_scene, les structures DNA, les importeurs aether_io et les maillages évalués de aether_scene couvrent des données persistées, les sommets, les faces et les transformations. Une scène Blender vivante, ses dépendances et toutes ses propriétés évaluées ne sont pas récupérées par cette voie. Les formats image et le compositeur n'ont pas de commande homologue dans ce pont. Leurs tests sont indépendants.

## Reprise : vérifications d'exécution sur le poste

| Domaine | Résultat mesuré | Limite |
|---|---|---|
| AVIF, JPEG2000/JP2, WebP | Blender 5.2.2 écrit puis rouvre trois images de synthèse 32 × 32. FFprobe identifie AV1, JPEG2000 et WebP ; FFmpeg décode les trois, avec couples noir/blanc respectifs (0,255), (3,255), (0,255) en niveaux de gris sur 8 bits. Fichiers de 412, 271 et 62 octets. | L'exécution native est prouvée pour ces trois cas, pas pour tout fichier valide ni pour une réimplémentation Rust. |
| OIDN | Cycles sur CPU, même scène 64 × 64 et même graine avec et sans OPENIMAGEDENOISE : 4 096 pixels modifiés sur 4 096, RGB finis ; écart maximal 0,3707265 avec l'entrée bruitée. | Comparaison d'action du filtre, pas de qualité par rapport à une vérité terrain. Le chemin AETHER Rust n'est pas branché. Avertissement de découverte CUEW conservé ; le test ne demande aucun GPU. |

Rejouer les sondes :
```powershell
python tests/differential/verify_codex_runtime_codecs.py
python tests/differential/verify_codex_runtime_oidn.py
```
Résultats bruts et commandes exactes : `mapping/codex_runtime_codecs_parity_report.json`, `mapping/codex_runtime_codecs_native_report.json` et `mapping/codex_runtime_oidn_parity_report.json`. Les fichiers EXR/images de test sont temporaires. Rien n'a été installé.

OSL en contexte réel : le CPU de Cycles compile un ShaderNodeScript de monde, puis rend 64 pixels RGB pour chacune des valeurs 0,25 et 0,5 de son paramètre. RGB observés sur tous les pixels égaux à (gain, gain/2, gain/4), erreur maximale 0, tolérance fixée 1e-6. Pas d'hôte ShaderNodeScript Rust autonome. Rejouer `python tests/differential/verify_codex_runtime_osl.py` ; résultat et commande Blender dans `mapping/codex_runtime_osl_parity_report.json`.

MSVC : CMake a tenté de configurer un projet C++ minimal et jetable avec `-G "Visual Studio 17 2022" -A x64`. Sortie 1 : « could not find any instance of Visual Studio ». Ni vswhere, ni cl sur PATH, ni KitsRoot10 dans les vues 32/64 bits du registre. GCC/Clang MinGW et les devlibs amont existent ; ce ne sont pas un SDK MSVC. La sonde n'a ni configuré ni altéré les sources de Blender et n'établit pas l'impossibilité d'une installation manuelle non déclarée. Rejouer `python tests/differential/verify_codex_windows_cpp.py` ; résultat brut : `mapping/codex_msvc_toolchain_probe.json`.
