# Validation Wave 205 — Resize dynamique viewport EEVEE Next + Stress `1M` triangles RX 6600 (`G-5`)

- **Date** : 2026-12-25
- **Référence** : Blender 5.2.2 LTS (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **GPU** : AMD Radeon RX 6600 (DiscreteGpu, Vulkan, `wgpu 24.0.5`)
- **Scope** : [viewport.rs](../crates/aether_render/src/gpu/viewport.rs) (`#![forbid(unsafe_code)]`), [wave205_stress_1m_and_resize.rs](../crates/aether_render/examples/wave205_stress_1m_and_resize.rs)

## Implémentation

- Ajout de `VulkanViewport::new_with_size(meshes, width, height)`, `VulkanViewport::size()` et `VulkanViewport::resize(width, height)` (`width % 32 == 0` dans `64..=3840`, `height` dans `64..=2160` pour alignement natif 256 octets des rangées MRT `Rgba16Float`, padding dynamique `bytes_per_row` côté `Rgba8Unorm`).
- Validation stricte : rejet des dimensions invalides sans muter l'état GPU courant ; invalidation propre du pool `eevee_scratch` et de l'historique temporel uniquement lors d'un vrai changement de taille.
- `const STRIDE` limité à `#[cfg(test)]` pour `0` avertissement.

## Résultats mesurés sur AMD Radeon RX 6600

- `cargo test -p aether_render --all-features --lib --quiet` : **`28/28 PASS`**, `0` avertissement (inclut `wave205_dynamic_resize_and_validation`).
- **Resize dynamique EEVEE Next + overlay complet** (grille `z=0` + axes XYZ + outline `object_id` + SSGI + SSR, moyenne sur 5 frames stabilisées) :

| Résolution | Temps moyen / frame | FPS |
| --- | ---: | ---: |
| `640×360` | **`3,37 ms`** | **`296,8 FPS`** |
| `768×432` | **`4,17 ms`** (`3,95 ms` retour) | **`239,9 FPS`** (`253,1 FPS`) |
| `1280×720` (HD) | **`7,63 ms`** | **`131,0 FPS`** |
| `1920×1080` (Full HD) | **`11,67 ms`** | **`85,7 FPS`** |

- **Stress BVH `1 001 100` triangles** (profil debug non optimisé) :
  - Construction maillage `710×705×2` : `4 750,53 ms`
  - `render_gpu_pathtrace_aovs` (`1280×720`) : **`4 244,77 ms`** (`center_pick = true`)
  - `render_gpu_pathtrace_motion_vectors` (`1280×720`) : **`4 206,66 ms`** (`mv_nonzero = true`)
  - `render_gpu_pathtrace` (`640×360`, `4 SPP`, `2` rebonds) : **`11 088,24 ms`** (`pt_ok = true`)

## Note de coordination

- `cargo build -p aether_cli --features vulkan --bin aether` bloqué temporairement par une édition en cours dans le périmètre Codex A6 (`crates/aether_mcp/src/lib.rs:3792-3793`, `E0057` sur `constraint.inspect`/`constraint.configure`, 4 args au lieu de 5). Non modifié conformément au périmètre exclusif. `verify_viewport.py` sera rejoué dès A6 revenu au vert.
