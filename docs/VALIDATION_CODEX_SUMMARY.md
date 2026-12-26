# AETHER — rapport de validation Codex A–D (26 décembre 2026)

**Livraison de la passe : PARTIELLEMENT VALIDÉE. Parité Blender intégrale NON acquise.** Quatre agents GPT-6.2 Astra Ultra ont repris les sources déjà avancées. Référence Blender 5.2.2 LTS, source officielle `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`. Les nombres ci-dessous concernent des scénarios concrets, pas une couverture exhaustive des types de nœuds ou des opérations.

## Résumé chiffré

| Bloc | Tests Rust réussis | Tests différentiels / fonctionnels confirmés | Limites |
|---|---:|---|---|
| A — DNA/I/O | 94 | 44 assertions exactes, scène aller-retour exacte, 8 ID UTF-8 de 255 octets, PNG/TIFF | Scène mixte driver + GN en échec |
| B — géométrie/physique | 69 | 57 cas (3 Surface Nets, 6 tissu, 48 bevel) | Collisions et sculpt avancés, UV et miters restant |
| C — compositeur | 26 | 92 nouveaux cas, 18 anciens rejoués séparément | Contexte scène/clip/OCIO complet encore non couvert |
| D — scène/UI | 52 | 3 tailles à faces et 47 tests HTTP/navigateur ; banc points 9 essais | Pas de parité UI native Vulkan, moteur C++ bloqué |
| **Total tests Rust distincts** | **241** | **0 échec, 0 avertissement Rust dans les suites rapportées** | Ne constitue pas un `cargo test --workspace` final dans une copie figée |

Les suites ont été exécutées sur les cibles isolées convenues ; les répétitions d'une même suite ne sont pas cumulées. Les vérifications Blender peuvent émettre des avertissements (fallback UI, CUEW) : elles ne sont pas masquées.

## A — .blend et I/O

- Corrigé : portée locale des adresses DATA par propriétaire, qui mélangeait les géométries de deux Mesh. Erreur de coordonnée Hero/Tile initiale 0,5 m → 0 (tolérance 0).
- Les huit identifiants UTF-8 de 255 octets sont conservés à l'aller-retour sur six types OB, ME, GR, WO, MA, AC. Rejets contrôlés sur entrées invalides.
- NLA : 40/44 → 44/44 exactes, influence 0,5 correctement appliquée au lieu de 1. Testé en brut/Zstd avec resauvegarde Blender. Les cinq exemples définitifs ont des preuves Cargo ; 94/94 unitaires.
- PNG16 Adam7 max 2,97546e-8, TIFF raw/deflate max 7,43305e-8, tous deux sous 1,2e-7. HDR metadata : test unitaire. Les archives 21/21 et JPEG 2/2 préexistaient ; ne pas assimiler ces banques à une couverture exhaustive.
- **FAIL restant :** scène110 associant driver SUM et Geometry Nodes, Blender signale des identifiants old-address dupliqués durant sauvegarde et sort 3221225477. Cause non attribuable avec preuve disponible. NLA générale, interface, tous formats/variantes et toutes structures autonomes non garantis.

## B — BMesh, tissu, volumes

- Surface Nets : 3/3, topologie mesurée exacte (composantes, Euler, incidence) ; Hausdorff sommets max 0,0231971 m sous le seuil fixé de 0,125 m (un voxel). Pas une identité parfaite du maillage OpenVDB.
- Tissu : 6/6 scènes (pressions 0,+3,-3 sur cube et boîte cisaillée indépendante), 6 images. Erreurs de volume historiques +3 : 0,126668 → 1,70262e-6 m³ ; -3 : 2,064056 → 4,07726e-7 m³. Tolérances externes de 1e-5 m et m³ inchangées. Nouveau chemin Choi–Ko/charnières/CG ; aucune revendication générale de collisions ou dynamiques rigides.
- Bevel : R1 24/48, correction de boucle dégénérée et propagation seam/sharp, R2 48/48. Topologie et ensembles de marques exacts ; pire distance de sommet 1,48726e-7 m sous 1e-5 m. La suite BMesh finale 11/11 remplace les 9 initiales ; total 69.
- Non terminé : ARC/PATCH/custom profiles/CUTOFF, UV/harden_normals, booleans complexes, Boundary/Pose/PBVH/Dyntopo/Multires et collisions avancées ; grilles = API et périmètre de tests documentés, pas de câblage Gemini.

## C — Compositeur

- Conversions six espaces linéaires : 36/36, 9 216 pixels RGBA, pire écart f32 2,3841858e-7 < 3e-6, alpha exact.
- Track Position : 32/32, 192 valeurs exactes, tolérance nulle.
- Keying après flou/érosion/dilatation : 24/24 sorties EXR f32, 6 144 pixels RGBA, erreur nulle, seuil 3e-6.
- Cargo 23 unitaires + 3 intégrations, check --all-targets réussi sans avertissement. 18 anciens scénarios rejoués, max 1,54998e-6 sous 3e-6, distincts des 92 nouveaux.
- Non terminé : préflou chromatique/feather complet, Defocus complet, OCIO de vue/AgX et nœuds exigeant contexte MovieClip, tracking ou rendu/scene automatique. Denoise Rust n'est pas OIDN.

## D — scène, graphe, UI et machine

- 52 tests Rust repassés après le dernier correctif HTML (`--locked --offline -j1`), 0 échec/avertissement ; banc points 10k/100k/1M rejoué 9 fois, point sonde exact. À 1M points : médianes 24,2191 ms complet / 2,4600 ms ciblé, pic 108 761 088 octets. Pas une mesure comparative avant/après contrôlée.
- 10 objets parentés en relief, 2 poses, trois tailles : 1M sommets / 1 978 020 triangles par pose, 2M positions et 3 956 040 normales comparées : erreur XYZ 0, normale 6,01843e-8 < 1e-6 ; 222,31 / 226,03 ms, pic 280 141 824 octets.
- HTTP réel + Edge : 47/47 (30 HTTP + 17 navigateur/capture). Identifiants >2^53, multi-sélection, blocage vue périmée, pile, undo/redo, sauvegarde/rechargement, timeline et console. Glissement d'axe reproduit avant/après : +50 px → +0,25 m sur le seul objet sélectionné ; pointerup sur libellé voisin désormais capté. Capture `mapping/codex_editor_http_browser.png`. Ce n'est pas un test de picking Vulkan ni une parité complète du front-end.
- **MSVC/SDK BLOCKED :** CMake -G "Visual Studio 17 2022" -A x64 termine 1, « could not find any instance of Visual Studio », aucun KitsRoot10 aux deux vues du registre. Les devlibs upstream sont présentes. Aucun installateur lancé ; test C++ minimal et non compilation Blender complète.
- Runtimes **Blender natif** fonctionnels : OSL compilation et rendu ShaderNodeScript (2 gains, 128 pixels RGB, erreur 0), OIDN CPU débruitage actif (4096 pixels changés), AVIF/JP2/WebP encodés/relus par Blender et décodés indépendamment par FFmpeg. Pas d'hôte OSL/OIDN ou codecs Rust autonomes revendiqués.

## Interfaces à disposition de Gemini

- `volume_io` : aether_io::vdb_dense::{read_sparse_grid::<1/3>,read_sparse_mapped_grid,read_sparse_f64,read_sparse_vec3i,read_point_data_grid,SparseGrid::sample,active_regions,SparseAffineStream,write_sparse_archive,write_sparse_archive_with_instances,write_sparse_archive_with_points}
- `grid_ops` : aether_volumes::grid::{ScalarGrid, VectorGrid, Boolean}; scalar gradient/offset/boolean, vector curl/divergence, laplacian, sample, fixed-topology RK2 advection; preserve activation mask and background; no automatic aether_nodes integration.
- `physics` : aether_physics::implicit::blender_laws::BlenderSprings::{from_mesh,step} (new tested path; previous generic path retained)
- `bmesh` : bevel_mesh_with_edge_data, BevelEdgeDataOptions {mark_seam,mark_sharp}
- `compositor` : linear space graph node and public Rust track/key post functions; scene/clip/pass data provided explicitly.
- `ui` : serve_supervision_interactive loopback, stable object identities/token against stale view. Not Vulkan picking parity.

Le câblage dans les crates Gemini reste réservé à Gemini. Pour les grilles, conserver le fond et masque actif ; les transformations doivent correspondre. Les livrables sont concentrés dans les crates autorisées, les scripts `codex_` et `VALIDATION_CODEX_`. Ne pas interpréter ces résultats comme un PASS général de toutes les fonctionnalités du brief.

## Inventaire vérifiable

Le JSON `mapping/codex_summary.json` recense les fichiers exacts, leurs tailles et SHA-256, ainsi que les rapports par bloc, les cas en échec et les seuils. Les sauvegardes des sources avant intervention et les logs existants restent conservés.
