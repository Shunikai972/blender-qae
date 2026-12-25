# Validation — Vague 190 (EEVEE Next `contact_shadows` + god-rays volumétriques ombrés dans le pool VRAM persistant `EeveeScratch` — `6.75 ms` / 148 FPS)

## Implémentation (`crates/aether_render/` uniquement)

- [volumetrics.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/volumetrics.rs) :
  - Extraction de `encode_contact_shadows_pass(...)` et `encode_volumetrics_shadowed_pass(...)`, réutilisées par `run_gpu_contact_shadows` et `run_gpu_volumetrics_shadowed` (zéro duplication de shader/binding).
- [viewport.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/viewport.rs) :
  - Ajout de `render_with_eevee_stack_live_ex(...)` (et délégation rétrocompatible depuis `render_with_eevee_stack_live`) chaînant les ombres de contact screen-space (en réutilisant `sc.direct_buf`, libéré après `SSGI`, donc **zéro allocation VRAM supplémentaire**) et le raymarch volumétrique ombré (god-rays) dans le **même `CommandEncoder`** unique.
  - Test unitaire vérifiant que `live_ex` produit un framebuffer `RGBA8` valide et distinct de `live1`.
- [wave177_eevee_perf.rs](file:///<AETHER_ROOT>/crates/aether_render/examples/wave177_eevee_perf.rs) : ajout de la mesure `live_eevee_cs_godrays_ms` (moyenne sur 10 frames après warmup).

## Performances mesurées (AMD Radeon RX 6600, Vulkan, `768×432`)

| Configuration | Temps (`ms`) | FPS éq. | Accélération vs W177 (`1213,94 ms`) |
| --- | ---: | ---: | ---: |
| W177 Multi-pass CPU readback (warm) | 1213,94 | 0,8 | 1,0× |
| W179 Single `CommandEncoder` (warm) | 612,20 | 1,6 | 2,0× |
| W183 Single-pass MRT `4×Rgba16Float` (warm) | 351,20 | 2,8 | 3,5× |
| W184 `EeveeScratch` live (SSGI+GI+SSR+Vol+Temp) | **3,67** | **272** | **331×** |
| **W190 `EeveeScratch` live_ex (+Contact Shadows + God-Rays)** | **6,75** | **148** | **180×** |

*(À titre de comparaison, les passes isolées avec allocations + readback `Vec<[f32; 4]>` à `256×144` coûtent `21,78 ms` et `21,25 ms`.)*

## Tests exécutés

- `cargo test -p aether_render --all-features --lib --quiet` : **25/25 PASS** (`4.51 s`, 0 erreur, 0 avertissement).
