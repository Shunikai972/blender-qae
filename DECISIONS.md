# Décisions d'architecture — AETHER

## ADR-001 — Sous-répertoire `aether/` isolé
AETHER est isolé dans son propre répertoire afin de préserver les fichiers et projets indépendants.

## ADR-002 — Version de référence Blender : `v5.2.2` LTS
Choix motivé par la présence exacte de `Blender 5.2.2 LTS` (hash `d13f752e3b9c`) déjà installé sur la machine. Le tag Git officiel `v5.2.2` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`) correspond bit pour bit à l'exécutable de référence. Clone shallow `--depth 1 --branch v5.2.2 --single-branch` (avec objets LFS) pour reproductibilité rapide.

## ADR-003 — Toolchain Rust : `stable-x86_64-pc-windows-gnu`
Aucun Visual Studio Build Tools / MSVC n'étant installé, `rustup` est configuré en `stable-x86_64-pc-windows-gnu` (`rustc 1.100.1`), sans dépendance à MSVC.

## ADR-004 — Workspace Cargo minimal et réel (7 crates)
Plutôt que de créer ~35 crates vides, seuls 7 crates avec code réel et tests sont créés en Phase 0–1 :
`aether_core`, `aether_math`, `aether_geometry`, `aether_semantics`, `aether_scene`, `aether_mcp`, `aether_cli`.
Les crates futurs (`aether_dna`, `aether_bmesh`, `aether_modifiers`, `aether_cycles`, etc.) seront ajoutés uniquement lors de l'implémentation réelle de leur code.

## ADR-005 — Dépendances Cargo minimales & `#![forbid(unsafe_code)]`
Le workspace initial repose uniquement sur `serde` et `serde_json` (+ stdlib pour stdio et HTTP localhost). Tout `unsafe` est interdit par défaut à ce stade.

## ADR-006 — Séparation stricte entre backend Rust et pont Blender temporaire
Le pont Python (`blender_adapter/aether_bridge.py`) est strictement typé (aucun `eval`/`exec` arbitraire) et marqué `blender_bridge_temporary` dans les sorties et `docs/PORTING_STRATEGY.md`. Il sera retiré en Phase 9.

## ADR-007 — Langage de requêtes Aether Geometry IR déclaratif
Les requêtes (`SELECT`, `MEASURE`, `FIND`, `VALIDATE`) sont lexées, parsées et typées dans un AST sûr en Rust (`aether_geometry::ir`), jamais transformées en code exécutable.

