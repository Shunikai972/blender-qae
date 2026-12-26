# Prochaines étapes — AETHER

## Priorité actuelle : prise en main de la couche hybride

Le kit MCP local et l’extension 1.0.8 sont préparés. Le code officiel Blender n’est pas à réécrire pour cette mission. Vérifier le manifeste `target/mistral_supervisor/AETHER_HYBRID_RELEASE_MANIFEST_1_0_8.json`, utiliser [le guide de démarrage](docs/AETHER_DEMARRAGE_FR.md). Validation GUI chez l’utilisateur et essai sur une copie d’un actif de production à réaliser explicitement ; le prototype a été testé sur des scènes synthétiques réelles. Préserver la version originale de chaque scène et le port Rust historique. Aucun générateur externe ni Nano nécessaire.


> Vagues 255–260 terminées (`105/105` `ShaderNodeKind` WGSL, `A2` & `A4` à `0 UNTESTED`, `152` rapports non-Codex **`1 005/1 005 PASS`**, `26/27` crates verts après fix `aether_render/Cargo.toml`).

1. **Aligner les `3` tests historiques `aether_mcp`** (`wave83_routes.rs` après maj `image.open_images` dans `tools/audit_operators.py`, `wave96_operator_verify.rs` pour `EDIT` mode, `wave98_all_families.rs` pour `SCULPT` mode) sans affaiblir les contrats stricts de Codex A6.
2. **Poursuivre le backlog `A1`–`A6` par vagues** (idéalement via `/goal`) : `A1` (`10` brosses sculpt restantes + `36 PARTIAL` + `quad.diagonal_experiment`), `A2` (`31 PARTIAL`), `A3` (`420` nœuds GN `UNTESTED` + `135 PARTIAL`), `A4` (`25 PARTIAL`), `A5` (`13 PARTIAL`), `A6` (`2 165` opérateurs historiques `UNTESTED` + `60` non routés).
3. **Blocages environnementaux conservés** : `OSL` (`oslc`/`liboslexec.dll` absents) et compilation complète `upstream/blender` (MSVC absent).

> Mise à jour du 26/12 : extension 1.0.8 installée et pont GUI lecture seule réel testé sur un cube dans le profil habituel. Test sur actif de production toujours à faire.
