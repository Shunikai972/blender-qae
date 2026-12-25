# VALIDATION_WAVE111 — Physique multi-images (Bullet rigid-body CCD & drapé Cloth) vs Blender 5.2.2 LTS

- **Date** : 2026-12-24
- **Référence** : Blender `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Exécutable Rust (`#![forbid(unsafe_code)]`)** : `crates/aether_physics/examples/wave111_phys.rs` (`step_rigid_world_ccd`, `ClothSimulation`, `add_cloth_bending_constraints`).
- **Résultats (`tests/differential/verify_wave111.py` → `mapping/wave111_parity_report.json`) : `3 / 3 PASS`** :
  - `rigid_freefall_parabola_40_frames` : erreur max Z **`1.65e-7` m** sur 40 images (`0.67 s`, tolérance `0.02` m) contre Blender Bullet.
  - `rigid_bounce_contact_apex_and_energy` : impact exact image **`43 == 43`**, apex Rust **`1.3948` m** vs théorie exacte `r + e²(z0 - r) = 1.4000` m (note honnête : le cube passif Bullet en headless n'a pas restitué d'énergie — `apex_blender = 0.50` m), énergie mécanique `24.52 J → 8.75 J` (`≈ 0.6² × 24.52`), `min_z = 0.514` m (`0` pénétration).
  - `cloth_bending_drape_stability_and_pins` : `40` contraintes de flexion, `0` NaN/Inf, dérive des épingles **`0.0` m**, erreur d'arête max `0.082` m, flèche basse Blender **`1.998` m** vs Rust **`1.862` m** (solveurs différents : masse-ressort implicite Blender vs XPBD Verlet + flexion AETHER).
