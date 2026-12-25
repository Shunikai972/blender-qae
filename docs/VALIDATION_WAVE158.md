# Validation Wave 158 — Pipeline live EEVEE Next (`SSGI` + `SSR` + `IrradianceVolume`) exposé dans `aether_ui`

- **Référence Blender** : `Blender 5.2.2 LTS` (`d13f752e3b9c4f8c261cda552b1021f8bcc0382c`)
- **Date** : 2026-12-24
- **Composants livrés (pur Rust, `#![forbid(unsafe_code)]`)** :
  - `VulkanViewport::render_with_eevee_stack` ([viewport.rs](file:///<AETHER_ROOT>/crates/aether_render/src/gpu/viewport.rs)) enchaîne en pur compute WGSL `SSGI`, `IrradianceVolume` optionnel et `SSR` sur **AMD Radeon RX 6600 Vulkan**.
  - Endpoint localhost `/api/view_eevee/<az>/<el>/<zoom>/<pan_x>/<pan_y>/<persp>/<ssgi>/<ssr>` ([lib.rs](file:///<AETHER_ROOT>/crates/aether_ui/src/lib.rs)) avec validation stricte des bornes (`ssgi` `0..=4`, `ssr` `0..=1`, HTTP `400` hors plage).
- **Vérifications live** :
  - `cargo test -p aether_ui --quiet` : **`4/4 PASS`**, `0` avertissement.
  - `cargo build -p aether_cli --bin aether --features vulkan --quiet` : EXIT `0`, `0` avertissement.
  - [verify_viewport.py](file:///<AETHER_ROOT>/tests/verify_viewport.py) : `Vulkan OK, UV/HDRI/shadows/FaceId/WorldPos/pick_face/interactive/EEVEE-SSGI-SSR OK, deterministic reset, rejected requests`.
