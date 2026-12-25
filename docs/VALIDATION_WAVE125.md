# VALIDATION_WAVE125

## Objectif
Réduire encore le périmètre d'exécution de `blender_adapter/aether_bridge.py` (Phase 9) : faire basculer `blender.inspect_blend` sur **`aether_dna::BlendFile::open` + `load_blend_objects` pur Rust par défaut** (zéro processus Blender lancé).

## Fichiers modifiés
- `crates/aether_mcp/src/lib.rs` (`blender.inspect_blend` : backend `"rust_native_aether_dna"` par défaut ; `use_blender_bridge: true` reste opt-in pour comparaison différentielle).

## Périmètre bridge restant
- `blender.compare_cube_bevel` (outil explicite de comparaison différentielle contre Blender 5.2.2 LTS) et `blender.inspect_blend` uniquement si `use_blender_bridge: true`.
- Aucun workflow cœur du moteur ne lance Blender.
