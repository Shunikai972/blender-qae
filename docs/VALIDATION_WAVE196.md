# Validation — Vague 196 (`RANDOM_WALK_SKIN` exact Cycles BSSRDF, non cassant pour Codex)

## Implémentation (`crates/aether_render/` uniquement — 0 rupture `PrincipledBsdf`)

- [tree.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/pathtrace/tree.rs) : ajout du socket optionnel `"Subsurface Skin"` (défaut `0.0`) sur `PrincipledBsdf` encodé en signe négatif dans `sss_ior` afin de préserver intégralement la signature struct `ShaderNodeKind::PrincipledBsdf` utilisée par `aether_cli`, `aether_mcp` et `aether_cinematics`.
- [pathtrace.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/pathtrace.rs) :
  - Port de `bssrdf_dipole_alpha_prime` et `bssrdf_skin_radius_scale` (`upstream/blender/intern/cycles/kernel/closure/bssrdf.h:30-87`, solveur bissection 12 itérations, `fourthirdA`, mise à l'échelle `sqrt(3*(1 - alpha'))` par canal RGB).
  - Port de `subsurface_entry_bounce` (`integrator/subsurface.h:29-67`) : 50 % rebond diffus cosinus / 50 % réfraction GGX VNDF `alpha = 1.0` utilisant `Subsurface IOR` sans double atténuation Fresnel (`svm/closure.h:501-503`).
- Exemple & suite différentielle : [wave196_cycles_rw_skin.rs](file:///<AETHER_ROOT>/crates/aether_render/examples/wave196_cycles_rw_skin.rs), [verify_wave196.py](file:///<AETHER_ROOT>/tests/differential/verify_wave196.py), [wave196_parity_report.json](file:///<AETHER_ROOT>/mapping/wave196_parity_report.json).

## Résultats différentiels vs Blender 5.2.2 LTS (`d13f752e3b9c`, float32 EXR, BOX filter, `use_adaptive_sampling = False`, patch central `4×4`, 4096 SPP Blender / 2048 SPP AETHER)

| Cas | Blender 5.2.2 LTS | AETHER Vulkan | `max_err` | Tolérance | Statut |
| --- | --- | --- | ---: | ---: | --- |
| `cycles_vulkan_rw_skin_ior14` | `[0.8093, 0.5052, 0.3615]` | `[0.7788, 0.4839, 0.3337]` | `3.05e-2` | `0.080` | PASS |
| `cycles_vulkan_rw_skin_ior18` | `[0.8111, 0.5087, 0.3647]` | `[0.7650, 0.4650, 0.3318]` | `4.61e-2` | `0.080` | PASS |
| `cycles_vulkan_rw_skin_backlit` (`0.25 m`) | `[0.0000, 0.0007, 0.0000]` | `[0.0000, 0.0008, 0.0000]` | `7.84e-5` | `0.060` | PASS |

## Tests unitaires et régressions

- `cargo test -p aether_render --all-features --lib --quiet` : **25/25 PASS** (`14.44 s`, **0 erreur, 0 avertissement** après suppression de `rm_key`).
- Régression `verify_wave180.py` : **4/4 PASS**.
- Régression `verify_wave176.py` : **3/3 PASS**.
