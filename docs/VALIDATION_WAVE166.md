# Validation — Vague 166

- **Référence Blender** : Blender 5.2.2 LTS (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`), Cycles CPU `float32` OpenEXR (`Raw`, monde noir, filtre pixel `BOX` width `1.0`).
- **Implémentation pur Rust / WGSL** ([pathtrace.rs](../crates/aether_render/src/gpu/pathtrace.rs), [tree.rs](../crates/aether_render/src/gpu/pathtrace/tree.rs)) :
  - **`Coat Tint` (loi de Beer)** selon `upstream/blender/intern/cycles/kernel/svm/closure.h:196-201` (`optical_depth = 1 / cosNT`).
  - **`Specular IOR Level`** exact (`closure.h:426-435`).
  - **`Subsurface Weight` / `Subsurface Scale`** mélangés avec la couche diffuse sur `PrincipledBsdf` via le helper factorisé `trace_rw_sss`.
- **Rapport** : [`mapping/wave166_parity_report.json`](../mapping/wave166_parity_report.json) — **`3/3 PASS`** (`0` échec).

| Test | Blender 5.2.2 LTS | AETHER Vulkan | `max_err` | Tolérance |
| --- | --- | --- | --- | --- |
| `cycles_vulkan_coat_tint_red` (`[0.8,0.2,0.1]`) | `[2.953492, 2.377388, 2.281404]` | `[2.958899, 2.394110, 2.300010]` | `0.0186` | `0.06` |
| `cycles_vulkan_principled_spec_zero` | `[0.600000, 0.400000, 0.200000]` | `[0.600000, 0.400001, 0.200000]` | `1.22e-6` | `0.01` |
| `cycles_vulkan_principled_sss_mix` (`sw=0.5`) | `[0.774520, 0.283490, 0.189288]` | `[0.776451, 0.274316, 0.178941]` | `0.0103` | `0.06` |

- **Non-régression** : `aether_render --all-features` **`19/19 PASS`**, `W165` **`3/3`**, `W164` **`2/2`**, `W161` **`6/6`**, `W155` **`3/3`**, `W156` **`4/4`**, `W159` **`3/3`**, `W160` **`3/3`**, `W117` **`4/4`**.
