# AETHER · Validation de la vague 88

GPU matériel : **AMD Radeon RX 6600** (Vulkan via `wgpu 24.0.5`).

## Évolutions livrées (pur Rust, `#![forbid(unsafe_code)]`)

- **`crates/aether_render/src/gpu/viewport.rs`** :
  - Caméra **perspective** et **orthographique** configurables (`orbit`, `pan`, `zoom`).
  - Passes GPU temps réel `ViewportMode::{Shaded, Normals, Depth, ObjectId, Wireframe}` :
    - `Shaded` : éclairage de studio GGX inspiré Cook-Torrance (`metallic`, `roughness`, `base_color`, hémisphère, rim).
    - `Normals` : normales vues encodées RGB.
    - `Depth` : profondeur linéarisée.
    - `ObjectId` : identifiant d’objet 24 bits exact par pixel pour **`pick_object_id(px, py, ...)`**.
    - `Wireframe` : surimpression filaire anti-aliasée par coordonnées barycentriques GPU (`fwidth`).
  - Rétrocompatibilité totale avec `VulkanViewport::render(azimuth, elevation, zoom)` pour `aether_ui` et `verify_viewport.py`.

## Vérifications exécutées

- `cargo test -p aether_render --features vulkan --quiet` : **`4 / 4 PASS`** (`0.15 s`, 0 avertissement).
  - Couvre l’orbite, la profondeur, les modes `Shaded`/`Normals`/`Depth`/`Wireframe`, la projection perspective et le picking pixel→objet (`Some(0)` gauche, `Some(1)` droite, `None` entre les deux).
- `cargo build --quiet -p aether_cli --features vulkan --bin aether` : **code 0**.
- `python tests/verify_viewport.py` : **`Vulkan OK, two distinct frames, deterministic reset, three rejected requests`** (code 0).

## Limites connues

- Le viewport Vulkan n’expose pas encore d’ombres portées, de textures UV/HDRI, de path tracing GPU multi-rebonds ni de comparaison pixel-à-pixel contre DRW/Cycles/EEVEE de Blender.
- L’interface web `aether_ui/src/viewport.html` utilise encore la signature `render(azimuth, elevation, zoom)` par défaut ; l’exposition des contrôles perspective/pan/modes/picking HTTP fait partie du chantier UI (vague 94).
