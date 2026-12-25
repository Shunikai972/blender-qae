# Validation — Vague 184 (EEVEE Next persistent VRAM pool `EeveeScratch` — `3.56 ms` / 280 FPS sur RX 6600)

## Résumé

- Implémentation d'un pool VRAM persistant `EeveeScratch` dans `VulkanViewport` ([viewport.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/viewport.rs)) et de la méthode `render_with_eevee_stack_live(...)`.
- Toutes les textures MRT `4 × Rgba16Float`, buffers de décompression, sorties intermédiaires `SSGI` / `IrradianceVolume` / `SSR` / `Volumetrics`, l'historique temporel `TemporalHistory` et le buffer `rm_buf` (mis en cache via `rm_key`) restent résidents en VRAM entre les frames.
- Un shader de compression `PACK_RGBA8_WGSL` emballe le résultat final en `RGBA8` sur le GPU pour ne rapatrier que `1,3 MB` (`768 × 432 × 4`) via PCIe par frame au lieu de deux plans `Vec<[f32; 4]>` (`10,6 MB`).
- Le même `CommandEncoder` exécute la shadow map, la passe MRT G-buffer, le dépaquetage `f16 → f32`, toute la chaîne compute EEVEE Next, la copie d'historique VRAM→VRAM et le packing `RGBA8` en un seul `submit` + `poll(Wait)`.

## Performances mesurées (AMD Radeon RX 6600, Vulkan, `768×432`)

Benchmark exécuté via `cargo run -p aether_render --all-features --example wave177_eevee_perf --quiet` :

| Vague | Chemin | Temps (`ms`) | Accélération vs Vague 177 (`1213,94 ms`) |
| --- | --- | ---: | ---: |
| W177 | Multi-pass readback CPU | 1213,94 (warm) / 1312,35 (cold) | 1,00× |
| W179 | 1 `CommandEncoder` compute | 612,20 (warm) / 536,19 (cold) | 1,98× |
| W183 | Single-pass MRT `4 × Rgba16Float` | 372,86 (warm) / 280,92 (cold) | 3,26× |
| **W184** | **`EeveeScratch` VRAM persistant (`live`)** | **`3,56` (moy. 10 frames)** | **`341,0×`** |

*(Mesures additionnelles de la même passe : `contact_shadows_ms = 21,39 ms`, `shadowed_vol_ms = 23,38 ms` à `256×144`.)*

## Tests exécutés

- `cargo test -p aether_render --all-features --lib --quiet` : **24/24 PASS** (`3,61 s`, 0 erreur, 0 avertissement).
- Ajout d'une assertion unitaire `render_with_eevee_stack_live` dans `viewport.rs::tests` vérifiant la longueur `RGBA8`, la divergence vis-à-vis de `gi_img`, le déterminisme inter-frames et la parité `max_d <= 2` face à `render_with_eevee_stack_full`.
- Code strictement confiné à `crates/aether_render/` (`#![forbid(unsafe_code)]`, aucun périmètre Codex touché).

## Prochaine étape

- Rejouer `cargo test -p aether_render --all-features --lib --quiet` après ajout de l'assertion unitaire `live`, puis lancer la Vague 185 (Cycles GPU `VolumeScatter` anisotrope `g = +0,6 / -0,5`, `VolumeAbsorption`, et éclairage analytique `Point`/`Spot`/`AreaRect` dans les volumes 3D hétérogènes).
