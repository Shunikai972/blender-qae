# Validation — Vague 165

- **Référence Blender** : Blender 5.2.2 LTS (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`), Cycles CPU `float32` OpenEXR (`Raw`, monde noir, filtre pixel `BOX` width `1.0`).
- **Implémentation pur Rust / WGSL** ([pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs), [tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs)) :
  - **Traçage 3D des faces opposées** (`trace_scene`) dans `RANDOM_WALK` SSS (`kind = 15u`, `ior > 1.01`) : les marches libres sortant par la face arrière d'une paroi fine (`0.15 m`) évaluent réellement le soleil rétro-éclairé et l'occlusion au point de sortie 3D.
  - **Sous-lobe Clearcoat `PrincipledBsdf`** (`Coat Weight`, `Coat Roughness`, `Coat IOR`) : GGX diélectrique + Fresnel exact + atténuation de couche `(1 - cw * f_coat)` selon `upstream/blender/intern/cycles/kernel/svm/closure.h:147-176`.
  - **Sous-lobe Transmission `PrincipledBsdf`** (`Transmission Weight`, `IOR`) : réfraction/réflexion diélectrique stochastique sur `PrincipledBsdf`.
- **Rapport** : [`mapping/wave165_parity_report.json`](../mapping/wave165_parity_report.json) — **`3/3 PASS`** (`0` échec).

| Test | Blender 5.2.2 LTS | AETHER Vulkan | `max_err` | Tolérance |
| --- | --- | --- | --- | --- |
| `cycles_vulkan_thin_sss_backlit` (`0.15 m`) | `[0.572835, 0.382440, 0.320745]` | `[0.547849, 0.387520, 0.335360]` | `0.0250` | `0.12` |
| `cycles_vulkan_coat_black` (`cr = 0.25`) | `[2.185459, 2.185459, 2.185459]` | `[2.185149, 2.185149, 2.185149]` | `0.000311` | `0.05` |
| `cycles_vulkan_transmission` (`IOR = 1.5`) | `[0.925000, 0.925000, 0.925000]` | `[0.937500, 0.937500, 0.937500]` | `0.0125` | `0.08` |

- **Non-régression** : `aether_render --all-features` **`19/19 PASS`**, `W164` **`2/2`**, `W161` **`6/6`**, `W155` **`3/3`**, `W156` **`4/4`**, `W159` **`3/3`**, `W160` **`3/3`**, `W117` **`4/4`**.
