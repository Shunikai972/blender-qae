# Feuille de route — AETHER

Calculée à partir des inventaires réels (`mapping/progress.json`).

- **Phase 0 — Source de référence** : Clone `v5.2.2` (`d13f752e3b9c`), introspection Blender 5.2.2 LTS, cartographie statique + runtime. [Contrôle du build Windows](../mapping/blender_build.json). Analyse Clang AST restante.
- **Phase 1 — Perception sur Blender original & serveur MCP Rust** : Crates Rust fondamentaux + serveur MCP + adaptateur Blender temporaire + démonstration 18 étapes sans capture d'écran. *(En cours / initialisé).*
- **Phase 2 — Fondations Rust** : Extension `aether_dna` (lecture/écriture `.blend` SDNA), `aether_rna`, `aether_bmesh` mutable complet, `aether_depsgraph`.
- **Phase 3 — Modélisation** : Portage des opérateurs et modificateurs prioritaires (`BEVEL`, `SUBSURF`, `BOOLEAN`, `MIRROR`, `SOLIDIFY`, `ARRAY`) avec validation différentielle.
- **Phase 4 — Matériaux et rendu** : `aether_materials`, `aether_gpu`, `aether_eevee`, `aether_cycles`, rendu analytique multi-passes.
- **Phase 5 — Personnages & animation** : Sculpture, armatures, skinning, shape keys, IK/FK, mannequin + armure + détection collision temporelle (Démo 2).
- **Phase 6 — Physique & VFX** : Fluides, tissus, rigid bodies, particules, caches versionnés.
- **Phase 7 — Cinématiques** : Hiérarchie Production→Frame, analyse cadrage/visibilité, Démo 3 fantasy.
- **Phase 8 — Parité complète** : Traitement systématique des 200 entrées de `features.json` et des 2499 opérateurs.
- **Phase 9 — Indépendance** : Retrait de `blender_adapter/aether_bridge.py`.
