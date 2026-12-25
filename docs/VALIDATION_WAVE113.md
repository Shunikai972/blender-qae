# VALIDATION_WAVE113 — Textures UV GPU, HDRI/Env équirectangulaire et UI interactive live (`upload_meshes` + `transaction.undo`)

- **Date** : 2026-12-24
- **GPU vérifié** : AMD Radeon RX 6600 (`wgpu 24.0.5`, Vulkan, `#![forbid(unsafe_code)]`)
- **Implémentation Rust** :
  - `crates/aether_render/src/gpu/viewport.rs` :
    - Stride vertex étendu `44 → 52` B (`uv2` exact extrait depuis `mesh.uv_layers[0].face_corner_uvs`, repli planaire si absent).
    - Uniformes étendus `64 → 80` B (`env`: activation HDRI, exposition, activation texture UV).
    - Bindings `@binding(3)` `albedo_tex`, `@binding(4)` `color_samp`, `@binding(5)` `env_tex`.
    - Nouvelles méthodes `upload_albedo_rgba8(w, h, rgba)` et `upload_env_equirect_rgba8(w, h, rgba, exposure)`.
  - `crates/aether_ui/src/lib.rs` & `viewport.html` :
    - `handle_interactive_mutation` (`/api/move/<idx>/<dx>/<dy>/<dz>`, `/api/create/<name>/<size>`, `/api/undo` branché sur `transaction.undo`).
    - `serve_supervision_interactive(&mut AetherEngine, addr)` re-uploade le buffer GPU live via `VulkanViewport::upload_meshes` après chaque mutation (`serve_supervision` conservé pour compatibilité).
    - Boutons `+ Cube`, `X+0.5`, `Undo` ajoutés dans `viewport.html`.
  - `crates/aether_cli/src/main.rs` : sous-commande `supervise` basculée sur `serve_supervision_interactive`.
- **Résultats** :
  - `cargo test -p aether_render -p aether_ui --features vulkan --quiet` → **`4/4` + `3/3 PASS`** (`0` erreur, `0` avertissement).
  - `cargo build --quiet -p aether_cli --features vulkan --bin aether` + `python tests/verify_viewport.py` → **EXIT 0** (`Vulkan OK, UV/HDRI/shadows/FaceId/WorldPos/pick_face/interactive OK, deterministic reset, three rejected requests`).
