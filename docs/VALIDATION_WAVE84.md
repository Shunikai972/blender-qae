# AETHER · Validation de la vague 84

Référence Blender 5.2.2 LTS, tag v5.2.2, révision d13f752e3b9c. Les [mesures](../mapping/wave84_parity_report.json) et [l’audit des opérateurs](../mapping/wave84_operator_audit.json) détaillent le périmètre.

## Tests réels dans Blender

| Contrôle | Résultat observé |
|---|---|
| Inflate Y, Inflate Z avec masque | 30 et 25 sommets déplacés sur 482. Écarts maximum de 5,60 et 5,19 × 10⁻⁸ au plus. |
| Draw avec masque, Mask sur poids partiels | 20 modifications sur 289. Écart de position ≤ 3,73 × 10⁻⁹ et écart de masque ≤ 1,50 × 10⁻⁸. Les poids préexistants, la dureté centrale et la décroissance linéaire sont pris en compte. |
| USDC TRS | Translation, rotation XYZ et échelle d’un parent. Cinq matrices monde aux images 1, 7, 13, 19, 25. Écart maximal de 2,39 × 10⁻⁷ au plus. |
| Ogawa, topologie et UV | 8 sommets et 6 faces, puis 3 sommets et 1 face, puis retour au cube. UV comparées à chaque coin. Relecture aux images 1, 2, 3, 2, 1. |
| OpenVDB ZIP à origines signées | Deux feuilles adjacentes de part et d’autre de zéro. Grille 16 × 8 × 8. Intervalle X de −8,5 à 7,5. |
| Surface de volume | 642 sommets et 640 quadrilatères. Aire Blender 585,1663621 et Rust 585,1663604. Volume Blender 993,8749999 et Rust 993,875. La somme des aires polygonales utilise la norme du vecteur de Newell comme MeshPolygon.area. La somme des aires triangulées initiale reste accessible séparément. |
| Scènes .blend brute et Zstd | Ouverture avec load_ui=False et scripts désactivés. Deux maillages de 8 et 114 sommets, 6 et 128 faces, 30 i/s. Les tests contrôlent la translation, la rotation, l’échelle, les 24 UV du cube et le lissage par face. Blender valide les maillages sans correction et accepte une nouvelle translation. |
| Serveur stdio et scène MCP | Création de deux objets par JSON-RPC, refus de mesh.delete, sauvegarde Zstd via wm.save_as_mainfile et vérification des deux objets, positions et effectifs dans Blender. |
| Navigation texte | 11 états de texte identiques dans le serveur Rust et le véritable éditeur Blender, avec sélection arrière et caractères accentués. |

Lors d’un essai parallèle, le test de calcul Vulkan a signalé un adaptateur indisponible. Le rendu et le calcul partagent désormais une initialisation protégée et la même file de commandes. Cinq lancements consécutifs de la suite aether_render avec Vulkan ont réussi.

Les premiers essais ont révélé une taille de vecteur UV erronée qui provoquait une exception dans le lecteur Alembic, la dureté initiale de 0,5 de la brosse Mask et la différence entre les aires polygonales et triangulées. Tous ces cas sont couverts par la suite finale.

## Contrats et limites

- Le chemin autonome de **aether_dna** construit GLOB, Scene, ViewLayer, Collection, Object, Mesh et leurs DATA en Rust. Le seul dictionnaire de structures DNA1 de 134 572 octets est intégré à la compilation. Pour reproduire cette extraction, utiliser `cargo run -p aether_dna --example schema -- tests/ref_cube_522.blend crates/aether_dna/src/blender522.sdna`. Ce dictionnaire provient de Blender 5.2.2. Aucun fichier de scène de référence n’est lu lors de l’export. Le format vise les maillages polygonaux, coordonnées et UV, sans environnement de travail personnalisé, matériaux, armature ou pistes. Les exporteurs spécialisés historiques conservent leurs gabarits.
- Les outils `io.export_blend` et `io.export_blend_multi` écrivent les maillages évalués. Les modificateurs sont donc appliqués à la géométrie. Pour conserver une pile de modificateurs éditable, le chemin spécialisé reste distinct.
- Les zones acceptent la triangulation en éventail et la suppression suivant Z dans la chronologie. La triangulation n’augmente le nombre de coins que d’un facteur trois au maximum. Le budget de dix millions d’unités tient compte des attributs. Foreach par face réindexe les UV, attributs de points, faces, coins, arêtes, couleurs, groupes, régions et clés de forme. Les nouvelles diagonales reçoivent la valeur nulle. Foreach refuse la suppression et les transformations de topologie arbitraires restent hors périmètre.
- La lecture OpenVDB v224 gère 128 enfants racine au plus, 512 tuiles internes, 8 192 feuilles, quatre millions de voxels environ et 32 Mio en entrée. La conversion Surface Nets pour MCP et les nœuds construit une géométrie évaluée. Les cellules ambiguës, les tuiles de fond non nulles, les transformations non uniformes et les codecs supplémentaires restent à étendre.
- L’export Ogawa accepte 1 à 255 échantillons uniformes. Une couche UV doit être présente à chaque échantillon ou toujours absente. La lecture Rust des séquences reste partielle. Le test USDC porte sur un seul parent et l’ordre de rotation XYZ.

## Opérateurs MCP

L’audit 83 avait compté des inscriptions dans des listes comme des implémentations natives. La vague 84 vérifie aussi les branches de traitement et les cas qui aboutissaient seulement à un journal, à un changement de révision ou à une autre opération. Le tableau généré `route_index.rs` commande les refus avant toute mutation. La détection repose sur des motifs statiques de code, avec des règles par famille. Une revue manuelle reste nécessaire après toute modification de la forme des handlers. Une mention native ne garantit pas la parité comportementale.

Sur 2 499 identifiants, 2 217 possèdent une route statique. Parmi eux, 486 sont déclarés natifs, 184 partagent un traitement à vérifier, 50 ont un traitement individuel à vérifier et 1 497 sont explicitement refusés. Les 282 identifiants sans route comprennent les 25 entrées de console, de script et d’exécution de texte désactivées. Les inscriptions de la vague 83 ne sont donc pas directement comparables aux déclarations natives de la vague 84.

Les 23 ajouts couvrent la navigation et la sélection de texte, la recherche et le remplacement exacts, la copie interne, les tags d’objets, les catalogues et les bibliothèques en mémoire. Les références aux objets utilisent leurs identifiants de scène. La durée de vie est celle du serveur. Aucun accès au presse-papiers du système, aucune installation de bibliothèque et aucune exécution Python. Exécuter `python tools/audit_operators.py` après toute modification du routage, puis le test `wave83_routes` qui lit le rapport 84.

## Utilisation de la vue Vulkan

Le serveur charge les fichiers passés sur la ligne de commande. Les formats acceptés sont OBJ, PLY, STL, GLB et les maillages .blend pris en charge par le lecteur. Le chemin de fichier n’est pas modifiable depuis l’API de la vue.

```powershell
cargo run --quiet -p aether_cli --features vulkan --bin aether -- supervise 127.0.0.1:8788 tests/aether_out.obj
```

Ouvrir http://127.0.0.1:8788/ puis utiliser le glisser, la molette, les flèches et les boutons de cadrage. Le navigateur affiche les pixels RGBA calculés par Vulkan. Les sommets, indices et tampons de profondeur restent sur le périphérique entre deux orientations. L’affichage est orthographique, 768 × 432, avec éclairage de studio et surfaces opaques. Le test GPU contrôle la couverture, la profondeur et le changement de caméra. Le test HTTP vérifie la répétabilité à la remise à zéro et le rejet de caméras invalides. Ces contrôles ne comparent pas les pixels au moteur DRW de Blender.

## Reproduction du contrôle final

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH;D:\msys64\ucrt64\bin"
$env:CARGO_HOME = "$PWD\target\cargo-home"
$env:TMP = $env:TEMP = "$PWD\tests"
$env:PYTHONDONTWRITEBYTECODE = '1'
$env:PYTHONUTF8 = '1'
python tools/audit_operators.py
cargo test --workspace --quiet
cargo test --workspace --all-features --quiet
cargo run --bin aether --quiet -- demo
foreach ($wave in 74,75,78,79,80,81,82,83,84) {
    python "tests/differential/verify_wave$wave.py"
    if ($LASTEXITCODE) { throw "Échec vague $wave" }
}
cargo build --quiet -p aether_cli --features vulkan --bin aether
python tests/verify_viewport.py
python tools/aether_mapper.py
```

Toutes les commandes du contrôle final ont renvoyé le code 0. Cargo a réussi 142/142 tests par défaut et 144/144 avec toutes les fonctionnalités, sans avertissement ni test ignoré. Les scripts 74, 75, 78, 79, 80, 81, 82, 83 et 84 totalisent 41/41 cas, respectivement 1, 1, 3, 5, 2, 2, 1, 13 et 13 réussites. Les 19 autres rapports conservent leurs 197 réussites historiques. Le cumul est de 238/238 sur 28 rapports. Les 200 statuts n’ont pas changé, les nouveaux contrôles approfondissent des fonctionnalités existantes.

## Fichiers concernés

- aether_dna · src/lib.rs, src/writer.rs, src/writer/standalone.rs, src/blender522.sdna, examples/schema.rs, examples/scene84.rs et tests/wave84_scene.rs.
- aether_geometry · src/lib.rs et src/isurface.rs. aether_sculpt · src/lib.rs.
- aether_io · src/usdc.rs, src/ogawa_scene.rs, src/openvdb.rs, src/vdb_dense.rs et tests/wave84_streams.rs.
- aether_nodes · src/lib.rs, src/catalog.rs, src/catalog_vol_inst.rs, src/attributes.rs, src/zones.rs et tests/wave84_attributes.rs.
- aether_mcp · src/lib.rs, src/extended.rs, src/ops_wave59.rs, src/ops_wave82.rs, src/ops_wave84.rs, src/route_index.rs, tests/wave83_routes.rs et tests/wave84_session.rs.
- aether_render · src/gpu.rs et src/gpu/viewport.rs. aether_ui · Cargo.toml, src/lib.rs et src/viewport.html. aether_cli · Cargo.toml, src/main.rs et examples/wave84.rs. Cargo.lock.
- tests/differential/verify_wave84.py, tests/verify_viewport.py, tools/audit_operators.py et tools/aether_mapper.py. Rapports JSON, cartographie, documentation générée et sept documents racine.
