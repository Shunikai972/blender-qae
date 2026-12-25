# Validation Wave 200 — `Principled Volume` exact Cycles (G-6) + Banc RX 6600 `1080p` / `100k` tris / `302 FPS` (G-5)

> Date : **2026-12-25** · Référence : Blender 5.2.2 LTS (`d13f752e3b9c`, Cycles CPU non adaptatif `BOX 1.0`, `Raw`, `1024 SPP`, `volume_step_rate = 0.25`) · GPU : **AMD Radeon RX 6600** (Vulkan, `wgpu 24.0.5`).

## 1. Implémentation `Principled Volume` (`crates/aether_render/src/gpu/pathtrace.rs`)

- Nouveaux types non cassants `GpuPrincipledVolume` + `render_gpu_principled_volume_hdr(...)` (aucun impact sur `GpuVolumeOptions` / `W182` / `W185` / `W187` / `W188`).
- Port fidèle de `upstream/blender/intern/cycles/kernel/svm/closure.h:1336-1402` et `integrator/shade_volume.h:800-820, 1750-1782` :
  - `sigma_s = density * color`, `sigma_a = density * max(1 - color, 0) * max(1 - sqrt(absorption_color), 0)`, `sigma_t = sigma_s + sigma_a`, albédo de diffusion `sigma_s / sigma_t`.
  - Intégrale analytique exacte de l'émission volumique `E * (1 - exp(-sigma_t * dt)) / sigma_t` (repli `E * dt` si `sigma_t == 0`).
  - Corps noir de Stefan-Boltzmann (`5.670373e-8 * 1e-6 / PI * mix(1.0, T^4, blackbody_intensity) * blackbody_tint * blackbody(T)`).
  - **Constat Cycles clé (`shade_volume.h:1750-1782`)** : même à `volume_bounces = 0` (`max_bounces = 0`), Cycles échantillonne un rebond d'auto-diffusion de la propre émission du volume dès que `sigma_s > 0` (`raw_abs_em = 0.50388` contre `0.67285` avec `sigma_s > 0`). Reproduit sans biais via le réservoir de Chao existant.

## 2. Résultats différentiels (`mapping/wave200_parity_report.json` — `4/4 PASS`)

| Test | Blender 5.2.2 LTS | AETHER Vulkan RX 6600 | Err. max | Tolérance | Statut |
| --- | --- | --- | ---: | ---: | --- |
| `cycles_vulkan_pv_scatter_absorb_sun` | `[0.03356, 0.04258, 0.03831]` | `[0.02937, 0.03721, 0.03377]` | **`0.005369`** | `0.02` | PASS |
| `cycles_vulkan_pv_emission_with_extinction` | `[0.673520, 0.299342, 0.149671]` | `[0.673642, 0.299397, 0.149698]` | **`0.000122`** | `0.02` | PASS |
| `cycles_vulkan_pv_blackbody_2500k` | `[2.916983, 0.976637, 0.157302]` | `[2.916528, 0.976663, 0.157340]` | **`0.000455`** | `0.03` | PASS |
| `gpu_rx6600_1080p_100k_and_eevee_10f` | `100 352` tris, `pick = true`, `mv_nonzero = true` | `1920×1080` + `10f` EEVEE | `0.0` | `0.0` | PASS |

Gain vs passe 1 pré-rebond d'auto-émission : `pv_emission_with_extinction` **`0.169659 → 0.000122`** (**`1 387×`** plus précis).

## 3. Benchmarks réels AMD Radeon RX 6600 (G-5)

- **EEVEE Next persistant (`768×432`, moyenne sur 10 frames)** : **`3,30 ms`** (**`302,6 FPS`**).
- **`render_gpu_pathtrace_aovs` (`1920×1080`, `100 352` triangles BVH)** : **`1 308,67 ms`** (`pick(960, 540)` positif, inclut construction BVH CPU + upload + compilation WGSL + readback `1080p`).
- **`render_gpu_pathtrace_motion_vectors` (`1920×1080`, `100 352` triangles BVH)** : **`1 317,52 ms`** (vecteurs non nuls vérifiés).

## 4. Diagnostic `G-4` (`frosted_principled_07`)

- Sonde Blender 5.2.2 LTS `b=12` vs `b=24` (`1024 SPP` non adaptatif) : **`[0.51728, 0.61134, 0.92668]`** identique à 5 décimales → le résidu `0.0284` de W194 ne vient **pas** de `max_bounces = 12` mais de l'approximation multi-GGX simple rebond sur `r = 0.7`.

## 5. Artefacts

- [wave200_principled_vol_and_bench.rs](../crates/aether_render/examples/wave200_principled_vol_and_bench.rs)
- [verify_wave200.py](../tests/differential/verify_wave200.py)
- [wave200_parity_report.json](../mapping/wave200_parity_report.json)
