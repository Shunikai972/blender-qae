# Prochaines étapes — AETHER

> Archive native Rust : branche indépendante. La couche hybride et ses tests sont documentés sur `blender-hybrid`. Les compteurs de parité restent 160/200 PARITY_VERIFIED et 40 TESTED.

> Vagues 255–260 terminées (`105/105` `ShaderNodeKind` WGSL, `A2` & `A4` à `0 UNTESTED`, `152` rapports non-Codex **`1 005/1 005 PASS`**, `26/27` crates verts après fix `aether_render/Cargo.toml`).

1. **Aligner les `3` tests historiques `aether_mcp`** (`wave83_routes.rs` après maj `image.open_images` dans `tools/audit_operators.py`, `wave96_operator_verify.rs` pour `EDIT` mode, `wave98_all_families.rs` pour `SCULPT` mode) sans affaiblir les contrats stricts de Codex A6.
2. **Poursuivre le backlog `A1`–`A6` par vagues** (idéalement via `/goal`) : `A1` (`10` brosses sculpt restantes + `36 PARTIAL` + `quad.diagonal_experiment`), `A2` (`31 PARTIAL`), `A3` (`420` nœuds GN `UNTESTED` + `135 PARTIAL`), `A4` (`25 PARTIAL`), `A5` (`13 PARTIAL`), `A6` (`2 165` opérateurs historiques `UNTESTED` + `60` non routés).
3. **Blocages environnementaux conservés** : `OSL` (`oslc`/`liboslexec.dll` absents) et compilation complète `upstream/blender` (MSVC absent).
