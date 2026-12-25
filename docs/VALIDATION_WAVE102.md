# VALIDATION_WAVE102 — Physique avancée (CCD, manifolds, friction de Coulomb, bending & self-collision tissu)

- **Date** : 2026-12-24
- **Implémentation Rust (`#![forbid(unsafe_code)]`)** :
  - `crates/aether_physics/src/advanced.rs` :
    - `add_cloth_bending_constraints` : contraintes diagonales de flexion entre sommets opposés d'arêtes intérieures partagées.
    - `resolve_cloth_self_collision` : grille de hachage spatiale (`cell = thickness`) séparant les sommets non adjacents avec **transfert complet de poussée** lorsqu'un des deux sommets est épinglé (corrigé après échec du premier test unitaire).
    - `step_rigid_world_ccd` : détection anti-tunneling balayée (`ccd_clamps`), manifolds de contact (`ContactManifold`), frottement tangentiel de Coulomb (`mu * jn`) et bilan énergétique (`KE + PE`).
- **Tests** : `cargo test -p aether_physics --quiet` → **`4 / 4 PASS`**.
