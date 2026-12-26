# AETHER – perception et langage géométrique IA (Nano/Astra)

## Inclusion spatiale prouvée, pas de simple AABB

`aether_semantics` peut désormais produire `inside` sur une contenance stricte dans un volume convexe fermé, orientable, connexe, genre 0. Le calcul vérifie des plans supports locaux, planéité et convexité des faces, tous les sommets du contenant et du contenu, marge numérique proportionnée à l'échelle, budget borné et absence de collision/contact d'après le BVH. Le cas concave, ouvert, ambigu, mal formé ou trop coûteux est volontairement non certifié. Aucun `Inside` n'est inventé via AABB ou estimation. Les identités et provenance sont sérialisées.

- Cargo `aether_semantics --lib` : 7/7 PASS.
- Cargo `aether_scene --lib --test mistral_semantic_world` : 4/4 + 2/2 PASS. Deux fixtures via `refresh_spatial_semantics_checked` (le chemin utilisé par `scene.inspect`) : parents transformés, rotation et scale non uniforme, identités stables après renommage, suppression d'inférence devenue fausse et conservation de relation utilisateur, rafraîchissement idempotent, tolérance invalide rejetée sans changement.

Ces tests n'établissent pas une preuve générale de contenance concave, ni toutes les relations sémantiques.

## Requêtes géométriques structurées

`aether_geometry::ir` prend en charge les décimales signées (dont `+.5`, `-.5`), exposants signés (`1e+3`) tout en conservant `1.` / `1.e3` et noms tels que `Cube.001` ou `NaN`. Les noms quotés préservent Unicode, guillemets/backslash échappés autorisés, mais les échappements non pris en charge, caractères de contrôle et nombres mal formés sont refusés. Budget avant allocation : 1 Mio, 4096 tokens. Aucun script arbitraire.

- `cargo test --locked --offline -j1 --target-dir target/mistral_supervisor/build -p aether_geometry --lib` : 22/22 PASS, aucun avertissement Rust dans le journal. Tests de parsing, topologie, BVH et remesh conservés.

Le test des transports MCP réels est une passe distincte, pas encore revendiquée par ce rapport.

## Empreintes
- `bb63943e150e55552eb65a52946f624e88e4a38ddc20b4303b2cd1d56f2b4cbb` `crates/aether_semantics/src/lib.rs`
- `36856449d93f01e793b77c09660fd3c5ba9a06fa0e362539f002e9ddd67b12eb` `crates/aether_scene/tests/mistral_semantic_world.rs`
- `57e4704beae48c1c30827d92485654af2b970ccf38fb5adfc7a2e92584ea06a2` `crates/aether_geometry/src/ir.rs`
- `a73749e0788dfe5d362571f0d03f88c247911eb8b15b8e12a8ea70ccb949bb85` `target/mistral_supervisor/semantic_inside.log`
- `c469803d6599af31b91f3014269820abd6f788bf17bb820f4881f7f7941bbf13` `target/mistral_supervisor/semantic_world.log`
- `0b079daf58e4bc5432e89a29944ead3a7639a0061d3adc5556fdeaf12bc9024b` `target/mistral_supervisor/geometry_ir.log`
