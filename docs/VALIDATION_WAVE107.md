# VALIDATION_WAVE107 — Passes Vulkan `FaceId` / `WorldPos`, tone-mapping ACES et picking pixel→face

- **Date** : 2026-12-24
- **Implémentation Rust (`#![forbid(unsafe_code)]`)** :
  - `crates/aether_render/src/gpu/viewport.rs` :
    - Nouveaux modes `ViewportMode::FaceId = 5` et `ViewportMode::WorldPos = 6`.
    - Stride vertex étendu de `40` à `44` octets (`pos3, norm3, bary3, obj_id, face_id`).
    - Courbe de tone-mapping rationnelle de type ACES appliquée au rendu `Shaded`.
    - Méthode `VulkanViewport::pick_object_face_id(px, py, ...)` retournant `Result<Option<(usize, usize)>, String>`.
    - Correction du commentaire d'uniforme `z=mode(0..6)`.
  - `crates/aether_ui/src/lib.rs` :
    - Exposition des modes `5` (`FaceId`) et `6` (`WorldPos`) dans `parse_view2`.
    - Route HTTP `/api/pick_face/<px>/<py>/<az>/<el>/<zoom>/<panx>/<pany>/<persp>` retournant `{"object_index", "face_index", "object_name"}`.
  - `crates/aether_ui/src/viewport.html` :
    - Options `Face ID` et `World Pos` ajoutées au sélecteur de rendu.
    - Clic sur le canvas branché sur `/api/pick_face/` avec affichage `Objet: <nom> · Face #<id>`.
  - `tests/verify_viewport.py` : vérifie les frames distinctes `Shaded`, `FaceId`, `WorldPos`, le picking objet+face au centre et `None` dans le coin.
