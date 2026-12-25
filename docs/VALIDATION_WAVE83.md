# Validation de la vague 83

La référence est Blender 5.2.2 LTS, révision `d13f752e3b9c`. Le script vérifie la version et le hash du processus avant chaque comparaison. Les [mesures](../mapping/wave83_parity_report.json) conservent les valeurs observées. Les rapports [78 à 82](VALIDATION_WAVES_78_82.md) et [l’audit 81](AUDIT_WAVE81.md) décrivent les versions précédentes.

## Résultats

| Contrôle | Observation | Portée |
|---|---|---|
| `sculpt_inflate_sphere_x` | 30 des 482 sommets déplacés, écart maximal 5,77 × 10⁻⁸ ou moins | Même topologie en entrée. Rust recalcule les normales pondérées par angle. Blender exécute `sculpt.brush_stroke` avec symétrie X et décroissance linéaire. |
| `repeat_indexed_body` | Les points aboutissent à x = 6 et 7 dans les deux moteurs | Quatre passages du graphe, avec le numéro d’itération connecté au déplacement X. |
| `vulkan_affine` | 129 points sur AMD Radeon RX 6600 | Les coordonnées calculées en WGSL sur trois groupes sont comparées à `mathutils.Matrix`. Le rendu interactif reste à réaliser. |
| `usdc_xform_samples` | Images 1, 7, 13 et 25 | Translation d’un parent Xform, dont une image interpolée, à 24 i/s. |
| `fbx_multibone` | Rotation finale de 60° et −30°, translation [3, 4, 5] | Pistes locales sur Root et Tip. |
| `fbx_zlib_export` | 482 sommets, 512 faces, tableau de positions de 11 568 à 3 895 octets | Décompression indépendante par zlib, lecture Rust des positions et contrôle des effectifs dans Blender. Le compresseur partagé utilise aussi les codes DEFLATE 285 et 29. |
| `ogawa_static` et `ogawa_standalone` | Cube seul, puis deux objets déformés sur trois images | Positions, première UV et normale de coin lues dans Blender. Topologie et UV fixes, 1 à 255 échantillons uniformes. Les empreintes de l’arborescence ne sont pas comparées aux empreintes produites par Alembic. |
| `vdb_zip` | 12 780 octets, 772 sommets et 768 faces | Deux feuilles séparées, import en volume et conversion en maillage. Chaque exécution crée un chemin distinct. |
| `exr_PIZ`, `exr_DWAA`, `exr_DWAB` | Écarts respectifs de 0, 0,00341796875 et 0,00341796875 | Écriture et lecture dans les deux sens, RGBA half 64 × 40. DWAA et DWAB sont avec pertes. |
| `text_multiline` | 14 états identiques | Sélection de mot, saut et permutation de lignes, indentation, retrait, tabulations et commentaires. Vérification du texte obtenu, sans équivalence générale de l’éditeur. |

## Contrats Rust

Les zones acceptent un `CatalogValue::Body(NodeTree)` via l’entrée `Body`. La structure `zones::Timeline` rejoue depuis la géométrie initiale lors d’un retour en arrière. Limites de 128 nœuds, 256 liens et 10 000 pas, avec un budget calculé sur la taille du maillage. Le graphe accepte un sous-ensemble sans expansion de topologie. Les faces de Foreach ont des coins indépendants. Les attributs personnalisés et les UV ne sont pas tous transférés lors de cette séparation.

Les courbes sont repérées par des suites de sommets adjacents. Une arête de fermeture indique une spline cyclique. L’attache à une surface transfère la translation de la racine par coordonnées barycentriques. Elle ne transporte pas un repère de rotation complet. Les calques Grease Pencil emploient `Layer` et `Frame` avec maintien de la dernière clé et écriture sur la nouvelle image. La fusion ajoute les traits de `Other Layer` sur l’image ciblée et conserve le calque source.

`GeometryNodeImportVDB` lit uniquement `Data` en mémoire. Le lecteur accepte les grilles float v224 à échelle uniforme, un enfant racine, des tuiles de fond nulles et des feuilles complètes brutes ou ZIP. Limites de 32 Mio en entrée, 8 192 feuilles et 4 194 304 voxels en sortie dense. Les autres variantes ne sont pas décodées.

## Serveur MCP

[Inventaire des opérateurs](../mapping/wave83_operator_audit.json) vérifié par interrogation des 2 499 descriptions. Les 2 194 routes statiques regroupent 1 811 déclarations natives et 383 routes signalées séparément. Ces dernières comprennent 315 identifiants partageant un traitement, 53 traitements individuels non vérifiés et 15 refus explicites qui ne faisaient auparavant que journaliser la demande. Les 305 autres identifiants n’ont pas de route. Les 25 entrées de script, console ou exécution de texte sont désactivées. Toute modification du routage doit être suivie de `python tools/audit_operators.py` puis du test `wave83_routes`.

## Reproduction locale

Depuis la racine AETHER sous PowerShell, avec Rust GNU 1.100.1 et le répertoire MSYS2 UCRT64 pour les outils de liaison. Le cache Cargo utilisé pour cette validation est local au projet. La suite 83 nécessite un adaptateur Vulkan. La compilation par défaut ne l’active pas.

```powershell
$env:PATH = "$env:USERPROFILE\.cargo\bin;$env:PATH;D:\msys64\ucrt64\bin"
$env:CARGO_HOME = "$PWD\target\cargo-home"
$env:TMP = $env:TEMP = "$PWD\tests"
$env:PYTHONUTF8 = "1"
python tools/audit_operators.py
cargo test --workspace --quiet
cargo test --workspace --all-features --quiet
cargo run --bin aether --quiet -- demo
foreach ($wave in 74,75,78,79,80,81,82,83) {
    python "tests/differential/verify_wave$wave.py"
    if ($LASTEXITCODE) { throw "Échec vague $wave" }
}
python tools/aether_mapper.py
```

Les commandes ci-dessus se sont terminées avec le code 0. Cargo a réussi 133/133 tests par défaut et 134/134 avec toutes les fonctionnalités, sans avertissement ni test ignoré. Les vagues 74, 75, 78 à 83 ont respectivement réussi 1/1, 1/1, 3/3, 5/5, 2/2, 2/2, 1/1 et 13/13. Les huit scripts relancés totalisent 28 cas sur 28. Le cumul de 225/225 provient de 27 rapports, dont les 19 autres ont été conservés. Le mapper limite aussi la lecture de chaque identifiant SPDX à sa ligne. Il recense 156 entrées PARITY_VERIFIED sur 200, 42 TESTED, une IMPLEMENTED, une BLOCKED et zéro DISCOVERED.

## Fichiers de travail

- `Cargo.lock` et manifestes de `aether_cli`, `aether_render`, `aether_io`. Ajout de `tinyexr_nrp`, `murmur3`, `wgpu` et `pollster` pour les codecs, les empreintes des échantillons et le calcul GPU.
- `crates/aether_io/src/` avec `lib.rs`, `alembic.rs`, `ogawa_scene.rs`, `usdc.rs`, `fbx_binary.rs`, `openvdb.rs`, `vdb_dense.rs`, `exr.rs`, `exr_codec.rs` et `exr_zip.rs`.
- `crates/aether_nodes/src/` avec `lib.rs`, `catalog.rs`, `catalog_extra.rs`, `catalog_geom.rs`, `curve_eval.rs` et `zones.rs`. Tests dans `tests/wave83_nodes.rs` de la crate.
- `crates/aether_render/src/{lib,gpu}.rs`, `crates/aether_sculpt/src/lib.rs`, `crates/aether_cli/examples/wave83.rs`.
- `crates/aether_mcp/src/{lib,ops_wave82,route_index}.rs` et `crates/aether_mcp/tests/wave83_routes.rs`.
- `tests/differential/verify_wave83.py`, `tools/audit_operators.py`, `tools/aether_mapper.py`, rapports, cartographies, documents générés et sept documents racine.
