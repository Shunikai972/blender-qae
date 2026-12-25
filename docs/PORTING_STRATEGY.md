# Stratégie de portage Rust — AETHER

## Principes

1. **Source de vérité** : Blender `v5.2.2` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`).
2. **Workspace Cargo incrémental** : ne créer des crates que lorsqu'elles portent un vrai code fonctionnel.
3. **Architecture Phase 0–1 (active)** :
   - `crates/aether_core` : IDs persistants, unités, repère, certitude, mémoire projet.
   - `crates/aether_math` : algèbre linéaire right-handed Z-up (`Vec3`, `Mat4`, `Quat`, triangles, plans, rayons).
   - `crates/aether_geometry` : mesh exact lossless, graphe topologique, BVH, intersections, clearance, SDF analytique/échantillonné, Geometry IR + parseur sûr.
   - `crates/aether_semantics` : graphe sémantique avec provenance et confiance.
   - `crates/aether_scene` : graphe de scène, révisions, transactions undo/redo, `.aether.json`, modélisation Rust initiale (primitives, transforms, bevel chanfrein initial).
   - `crates/aether_mcp` : serveur MCP natif Rust (`stdio` + Streamable HTTP localhost) avec découverte dynamique.
   - `crates/aether_cli` : binaire `aether` (`mcp-stdio`, `mcp-http`, `demo`, `inspect`).
4. **Registre de migration (composants historiques temporaires)** :
   - `blender_adapter/aether_bridge.py` → invoque `Blender 5.2.2 LTS` headless pour exécuter les opérateurs/modificateurs Blender non encore portés et valider la parité différentielle. **Ce pont n'est jamais présenté comme un portage Rust terminé.**
5. **Séparation stricte** :
   - Code applicatif porté en Rust (`crates/*`)
   - Code historique encore utilisé (`upstream/blender` via `blender_adapter/`)
   - Bibliothèques tierces (`extern/`, `serde`, `serde_json`)
   - Pilotes GPU / shaders (à venir : Phase 4)
6. **Sécurité mémoire** : `unsafe` interdit par défaut (`#![forbid(unsafe_code)]`) dans tous les crates initiaux; exceptions futures strictement isolées et documentées.
