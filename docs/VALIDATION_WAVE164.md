# Validation — Vague 164

- **Référence Blender** : Blender 5.2.2 LTS (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`), Cycles CPU `float32` OpenEXR (`Raw`, monde noir, soleil directionnel `energy = π`, cube fermé `4 m`, `IOR = 1.4`, `Scale = 0.1`, `Color = [0.8, 0.3, 0.2]`).
- **Implémentation pur Rust / WGSL** :
  - [`crates/aether_render/src/gpu/pathtrace.rs`](../crates/aether_render/src/gpu/pathtrace.rs) : transport Monte Carlo **Cycles `RANDOM_WALK` SSS** pour `surface.ior > 1.01` sur `kind = 15u` (mapping Van de Hulst Eugene d'Eon 2016 depuis `upstream/blender/intern/cycles/kernel/integrator/subsurface_random_walk.h:80-94`, marche libre exponentielle Henyey-Greenstein 3D jusqu'à `256` rebonds = `BSSRDF_MAX_BOUNCES`, transmission Fresnel `IOR`).
  - [`crates/aether_render/src/gpu/pathtrace/tree.rs`](../crates/aether_render/src/gpu/pathtrace/tree.rs) : transmission optionnelle des sockets `Anisotropy` (`default = 0.0`) et `IOR` (`default = 1.0`, conservant `BURLEY` exact à `2.93e-7`).
- **Rapport** : [`mapping/wave164_parity_report.json`](../mapping/wave164_parity_report.json) — **`2/2 PASS`** (`0` échec).

| Test | Blender 5.2.2 LTS | AETHER Vulkan (256 rebonds) | `max_err` | Tolérance |
| --- | --- | --- | --- | --- |
| `cycles_vulkan_sss_rw_g0` (`g = 0.0`) | `[0.755962, 0.248556, 0.162156]` | `[0.729438, 0.238848, 0.154743]` | `0.0265` | `0.08` |
| `cycles_vulkan_sss_rw_g5` (`g = 0.5`) | `[0.751706, 0.230251, 0.134989]` | `[0.717819, 0.211034, 0.125936]` | `0.0339` | `0.08` |

- **Non-régression** : `aether_render --all-features` **`19/19 PASS`** (`0` avertissement), `W161` **`6/6`**, `W155` **`3/3`**, `W156` **`4/4`**, `W159` **`3/3`**, `W160` **`3/3`**, `W117` **`4/4`**.
- **Note honnête** : la marche libre actuelle modélise un demi-espace semi-infini sans intersection secondaire contre la face opposée des parois fines (ex. oreilles/ailes minces).
