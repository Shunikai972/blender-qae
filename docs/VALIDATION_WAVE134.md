# AETHER · Validation de la vague 134

## Extension des opérateurs headless `aether_mcp` (`+84` opérateurs réels)

- **Code ajouté** : `crates/aether_mcp/src/ops_wave134.rs`, branché dans `crates/aether_mcp/src/lib.rs` et enregistré dans `tools/audit_operators.py`.
- **Tests Cargo** : `cargo test -p aether_mcp --quiet` → **`18/18 PASS`** (`0` erreur, `0` avertissement).
- **Audit statique (`tools/audit_operators.py`)** :
  - `runtime = 2 499`
  - `routed = 2 217` (`61 / 77` modules intégralement routés)
  - **`described_native = 801`** (`+84` depuis `717`)
  - **`unverified = 0`**
  - `refused = 1 416` (`-84` depuis `1 500`), dont `25` commandes de script/console désactivées par sécurité (`script.*`, `console.*`, `text.run_script`).
  - `missing = 282` (`257` identifiants UI/éditeur/preferences/extensions/file/screen/ui non routés + `25` désactivés sécurité).

## Familles complétées

- `mesh.*` (`+2` : `dupli_extrude_cursor`, `intersect` via `BooleanOp::Intersection`) → **`167 / 167` (`100 %`)**.
- `geometry.*` (`+5` : `attribute_convert`, `color_attribute_convert`, `color_attribute_duplicate`, `color_attribute_render_set`, `geometry_randomization`) → **`9 / 9` (`100 %`)**.
- `collection.*` (`+10` : CRUD collections, exporteurs et importeurs).
- `marker.*` (`+11` : `add`, `camera_bind`, `delete`, `duplicate`, `make_links_scene`, `move`, `rename`, `select*`) → **`11 / 11` (`100 %`)**.
- `world.*` (`+2` : `new`, `convert_volume_to_mesh` via `aether_geometry::isurface::surface_nets`) → **`2 / 2` (`100 %`)**.
- `constraint.*` (`+18` : gestion complète des cibles, poids normalisés, pile, `inverse_matrix`, `distance`/`rest_length`, `apply`) → **`18 / 18` (`100 %`)**.
- `rigidbody.*` (`+10` : monde, objets, `mass_calculate` exact `|volume_signé| × densité`, `shape_change`, contraintes).
- `lattice.*` (`+7` : `make_regular` et sélections réelles sur `MeshSelection.verts`) → **`7 / 7` (`100 %`)**.
- `object.*` (`+10`) et `scene.*` (`+9` : `view_layer_*`, `aov`, `lightgroup`, `render_view_*`).

Toutes les opérations mutantes mettent à jour l'état réel d'`AetherEngine`/`Scene` et incrémentent la révision de scène ; les cibles inexistantes ou indices hors bornes sont rejetés explicitement.
