# Validation — Wave 209 (Gizmos 3D de transformation interactifs + `pick_gizmo_axis` dans `viewport.rs`)

> **Date** : 2026-12-25 · **GPU** : AMD Radeon RX 6600 (Vulkan, `wgpu 24.0.5`) · `#![forbid(unsafe_code)]`.

## 1. Livrables

- [viewport.rs](../crates/aether_render/src/gpu/viewport.rs) :
  - Nouveaux types publics `GizmoAxis { X = 1, Y = 2, Z = 3 }` et `GizmoConfig { origin, scale, active_axis }`.
  - Extension `EeveeScratch::overlay_uniforms` (`48 → 80` octets, zéro texture VRAM supplémentaire).
  - `VulkanViewport::render_with_eevee_stack_live_gizmo(..., gizmo: Option<GizmoConfig>)` (avec `render_with_eevee_stack_live_overlay` 100 % rétrocompatible) : dessin post-temporel des flèches de translation X/Y/Z (tiges + pointes coniques + disque pivot + surbrillance dorée de l'axe actif + tri profondeur inter-axes, **sans contamination de l'historique temporel**).
  - `VulkanViewport::pick_gizmo_axis(...)` : hit-test écran partageant exactement la même projection perspective/orthographique et le même near-clip `0.12` que `OVERLAY_WGSL` (rayon élargi sur les pointes, départage profondeur).
  - Correction mot-clé réservé WGSL `active → act_ax`.

## 2. Résultats vérifiés

- `cargo test -p aether_render --all-features --lib --quiet` : **`30/30 PASS`** (`7,95 s`, **`0` avertissement**).
- `wave209_transform_gizmo_render_and_axis_picking` :
  - Picking X / Y / Z exact en orthographique et en perspective, rejet hors gizmo (`None`), rejet `scale <= 0` (`Err` / `None`).
  - Rendu visible (`> 900` px) + surbrillance axe actif X (`> 250` px) + historique temporel strictement inchangé (`clean == base`).
  - Débit **RX 6600** (`768×432`, pile EEVEE Next complète + SSGI + SSR + grille + axes + outline + gizmo actif, moyenne 10 images) : **`4,27 ms` (`234,4 FPS`)**.
