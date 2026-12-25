# Vague 128 — compilation de Blender et contrôle du catalogue

## Résultat

Blender 5.2.2 LTS Release pour Windows x64 est compilé et installé dans [target/blender522/install](../target/blender522/install). Le binaire indique le commit `d13f752e3b9c`. Le sous-module officiel Windows utilise la révision `60d6e96b917568278d400a4024c98da0fb777338`. Les 1 276 fichiers Git LFS ont été récupérés. Le contrôle `git lfs fsck` a réussi. Le répertoire des sources officielles est propre.

MSVC 19.44.35230, le SDK 10.0.26100.0 et les archives de travail se trouvent sous `target/win-build`. Le script utilise les outils Git, Git LFS, Python, CMake et Ninja disponibles sur le poste. Il n’installe aucun composant global de Visual Studio. Les paquets sont identifiés par URL et empreinte SHA-256 dans [win_toolchain.lock.json](../tools/win_toolchain.lock.json). L’installation locale de Blender dépend du runtime VC++ déjà présent sur ce poste.

## Reproduction depuis AETHER

```powershell
& ./tools/build_blender.ps1 -Jobs 8
python tools/check_blender_build.py
python tests/differential/verify_wave128.py
python tests/verify_mapper_atomic.py
python tools/aether_mapper.py
python tools/generate_matrices.py
python tools/decompose_subsystems.py
```

Le premier essai a trouvé un pointeur LFS pour TBB. La récupération complète des bibliothèques et la vérification des empreintes ont corrigé ce point. Le premier lien final a échoué avec LNK1181 à cause d’un espace dans le chemin de `/PDBSTRIPPED`. Le script utilise `WITH_WINDOWS_RELEASE_STRIPPED_PDB=OFF` et garde le PDB privé. Le SDK OptiX est absent. CMake a désactivé ce moteur NVIDIA facultatif. Aucune modification du CMake amont n’a été nécessaire.

La [vérification locale](../mapping/blender_build.json) contrôle le compilateur résolu par CMake, 5 135 unités de compilation, les générateurs, le code produit et le binaire installé. Le [rapport de relecture](../mapping/wave128_parity_report.json) compare deux fichiers produits par `aether_dna/examples/scene84.rs`, brut et Zstandard. La version installée et celle compilée ici renvoient les mêmes noms, positions, échelles et nombres de sommets, faces, couches UV et faces lissées. Le résultat de ce contrôle de build est classé TESTED. Le portage en Rust des autres sous-systèmes reste indépendant.

## Catalogue MCP

Une lecture pendant la génération de `mapping/operators.json` a provoqué une erreur de découverte de `text.new`. Le générateur sérialise chaque fichier dans son répertoire avant remplacement atomique. Sous Windows, le chargeur MCP retente brièvement les ouvertures empêchées par un verrou de partage. Le test concurrent contrôle deux générations complètes et préserve le dernier fichier valide si la sérialisation échoue. Cinq exécutions consécutives ont réussi. Les deux suites de l’espace de travail ont ensuite passé tous leurs tests.

## Contrôles de session

| Commande ou ensemble | Résultat |
|---|---|
| `cargo test --workspace --quiet` | 159 réussites, 0 échec, 0 avertissement |
| `cargo test --workspace --all-features --quiet` | 166 réussites, 0 échec, 0 avertissement |
| `cargo run --bin aether --quiet -- demo` | code 0 |
| `cargo build -p aether_cli --bin aether --features vulkan --quiet` | code 0 |
| `python tests/verify_viewport.py` | code 0 |
| `aether.exe inspect-blend tests/ref_cube_522.blend` | code 0, rust_native_aether_dna |
| `cargo run -p aether_render --quiet --example verify_oidn` | code 0 |
| Suites 109, 114, 117, 118, 121, 122, 123, 126, 127 et 128 | 29/29 sur cette session |
| Rapports stockés dans mapping | 338/338 au cumul sur 54 rapports |
| Audits des opérateurs et nœuds, cartographie, matrices et décomposition | code 0 |

Les contrôles historiques sont hétérogènes. Certains comparent une référence analytique ou un fichier de test. Le nombre cumulé ne mesure pas un pourcentage du logiciel Blender.
