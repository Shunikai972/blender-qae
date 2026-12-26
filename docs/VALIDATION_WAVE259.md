# Validation Vague 259 — Fermeture des items `UNTESTED` `A4` (`abc.instances`, `particle.hair`)

- **Référence Blender** : `5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Crates** : `crates/aether_io/`, `crates/aether_physics/`
- **Rapport JSON** : `mapping/wave259_parity_report.json` (`3/3 PASS`, `0` échec)
- **Exemple / Test** : `crates/aether_io/examples/wave259_abc_instances.rs`, `tests/differential/verify_wave259.py`

## Modifications

1. **`crates/aether_io/src/codex_volumes/ogawa_index.rs`** (`abc.instances`, vérifié sur un vrai `.abc` d'instance de collection exporté par Blender 5.2.2 LTS avec `use_instancing=True`) :
   - Décodage de `isInstance=1` et de la propriété `/.instanceSource` (`is_instance`, `instance_source` sur `OgawaObject`).
   - `OgawaIndex::resolved_instances()` résout et valide chaque chaîne `(instance_path, prototype_path)` en rejetant les références pendantes et les cycles.
2. **`crates/aether_physics/src/hair.rs`** (`particle.hair`, exposé via `pub mod hair;` dans `crates/aether_physics/src/lib.rs`) :
   - Solveur PBD/XPBD de mèches de cheveux : racine épinglée, contraintes de longueur inextensibles (Gauss-Seidel), raideur de courbure vers la tangente de repos **invariante au nombre d'itérations** (`1 - (1 - k)^(1/iters)`), gravité, drag exponentiel, champs de force (`Wind`/`Vortex`/`Radial`), et collision sol + BVH (`xpbd::surface_contact`).

## Résultats

- `cargo test -p aether_physics --lib --quiet` : **`7/7 PASS`** (`0.08 s`, `0` avertissement).
- `cargo test -p aether_io --lib --quiet` : **`69/69 PASS`** (`0.05 s`, `0` avertissement).
- `python -u tests/differential/verify_wave259.py` : **`3/3 PASS`** (`["/Inst2/ProtoCube-0/Cube", "/ProtoCube/Cube"]`, `["/Inst1/ProtoCube-0/Cube", "/ProtoCube/Cube"]`).
