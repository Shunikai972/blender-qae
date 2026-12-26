# Validation — Vague 274 (`aether_sculpt` & `aether_physics` — brosses restantes & pression/coutures tissu)

- Date : 2026-12-25
- Référence : Blender 5.2.2 LTS (`v5.2.2`, hash `d13f752e3b9c`, commit `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- Mode : pur Rust (`#![forbid(unsafe_code)]`), 0 dépendance ajoutée, 0 avertissement.

## Ajouts
1. **`crates/aether_sculpt/src/brushes_w274.rs`** (câblé dans `crates/aether_sculpt/src/lib.rs`) :
   - `apply_pose_dab` (`sculpt_pose.cc`, modes `RotateTwist` et `ScaleTranslate` avec flood-fill topologique et lissage).
   - `apply_boundary_dab` (`sculpt_boundary.cc`, `Bend`/`Expand`/`Inflate`/`Grab`/`Twist` avec distance BFS depuis les boucles frontières).
   - `apply_cloth_dab` (`sculpt_cloth.cc`, intégration Verlet + contraintes PBD longueur/pin locales, modes `Drag`/`Push`/`Inflate`/`Pinch`).
   - `apply_simplify_dab` (enveloppe locale sur `dyntopo_w2::adaptive_detail`).
   - Statut : **`UNIT_TESTED`** (aucun oracle modal View3D headless dans Blender).
2. **`crates/aether_physics/src/cloth_pressure.rs`** (câblé dans `crates/aether_physics/src/lib.rs`) :
   - `compute_cloth_pressure_forces` (`F = P * A * n / 3` par triangle).
   - `apply_cloth_sewing_constraints` (ressorts de couture longueur 0 bornés par `max_move`, respectant les pins `inv_mass = 0`).

## Vérifications exécutées
- `cargo test --offline --target-dir target/sub_coord -p aether_sculpt --lib --quiet` : **EXIT 0** — **17/17 PASS** (`0.01s`).
- `cargo test --offline --target-dir target/sub_coord -p aether_physics --lib --quiet` : **EXIT 0** — **10/10 PASS** (`0.10s`).
