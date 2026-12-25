# Validation — Vague 187 (Diffusion volumique hétérogène multi-rebonds sur Vulkan GPU)

## Implémentation (`crates/aether_render/` uniquement)

- [pathtrace.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/pathtrace.rs) :
  - Ajout de `vol_sample_hg` portant `phase_henyey_greenstein_sample` (`upstream/blender/intern/cycles/kernel/closure/volume_util.h:36-50`).
  - Ajout de `volume_bounces: u32` (compacté dans `p.tex_dims.w >> 8u`, `0..=8`, rétrocompatible avec `GpuVolumeOptions::default()`).
  - Pour `volume_bounces == 0`, conservation du raymarch déterministe 32 pas (W182/W185).
  - Pour `volume_bounces >= 1`, échantillonnage sans biais en 1 passe par réservoir pondéré de Chao (`O(1)` registres, aucun tableau WGSL) avec poids exact `tr_entry * (pick_w_rgb * w_total / (pick_w * p_scat))` garantissant zéro double-comptage et zéro explosion de variance sur les volumes chromatiques épais.
- Mise à jour de `wave185_cycles_vol_ex.rs` (`volume_bounces: 0`).
- Exemple & suite différentielle : [wave187_cycles_vol_mb.rs](file:///<AETHER_ROOT>/crates/aether_render/examples/wave187_cycles_vol_mb.rs), [verify_wave187.py](file:///<AETHER_ROOT>/tests/differential/verify_wave187.py), [wave187_parity_report.json](file:///<AETHER_ROOT>/mapping/wave187_parity_report.json).

## Résultats différentiels vs Blender 5.2.2 LTS (`d13f752e3b9c`, float32 EXR, BOX filter, `use_adaptive_sampling = False`, 2048 SPP)

Scène : cube volumique `[4×4×4]` (`density = 0.6`, `color = [0.95, 0.90, 0.85]`, `g = 0.3`), soleil directionnel `4π`, monde noir.

| Cas | Blender 5.2.2 LTS | AETHER Vulkan | `max_err` | Tolérance | Statut |
| --- | --- | --- | ---: | ---: | --- |
| `cycles_vulkan_vol_bounces_0` | `[0.2057, 0.2162, 0.2268]` | `[0.2055, 0.2160, 0.2265]` | `2.50e-4` | `0.020` | PASS |
| `cycles_vulkan_vol_bounces_1` | `[0.4355, 0.4491, 0.4616]` | `[0.4316, 0.4455, 0.4583]` | `3.94e-3` | `0.030` | PASS |
| `cycles_vulkan_vol_bounces_2` | `[0.5931, 0.6031, 0.6110]` | `[0.5890, 0.5988, 0.6065]` | `4.47e-3` | `0.040` | PASS |

## Tests unitaires et régressions

- `cargo test -p aether_render --all-features --lib --quiet` : **24/24 PASS** (`13.41 s`, 0 erreur, 0 avertissement).
- Régression `verify_wave185.py` : **4/4 PASS**.
- Régression `verify_wave182.py` : **3/3 PASS**.
