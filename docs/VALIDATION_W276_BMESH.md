# Wave 276 — Validation parité BMesh & Géométrie contre Blender 5.2.2 LTS

- **Référence** : `C:\Program Files\Blender Foundation\Blender 5.2\blender.exe` (`5.2.2 LTS`, build hash `d13f752e3b9c`)
- **Crates vérifiés** : `aether_bmesh`, `aether_geometry`, `aether_sculpt` (`--target-dir target/sub_io_rig`, `--offline`, `#![forbid(unsafe_code)]`, 0 nouvelle dépendance Cargo, 0 avertissement)
- **Tests unitaires Cargo** : `42/42 PASS` (`aether_bmesh`: 8/8, `aether_geometry`: 17/17, `aether_sculpt`: 17/17)
- **Suite différentielle** : [`verify_w276_bmesh.py`](../tests/differential/verify_w276_bmesh.py) → [`w276_bmesh_parity_report.json`](../mapping/w276_bmesh_parity_report.json) : **`28/28 PASS`, `failed = 0`, `max_abs_error = 1.170e-06`**

## Fichiers modifiés et créés

- Modifiés :
  - [`crates/aether_geometry/src/lib.rs`](../crates/aether_geometry/src/lib.rs) : ajout de `ear_clip_polygon`, câblage dans `Mesh::triangulate()` pour faces `>= 4` sommets + test unitaire `concave_ngon_triangulation_matches_exact_area`.
  - [`crates/aether_bmesh/src/lib.rs`](../crates/aether_bmesh/src/lib.rs) : `BMesh::triangulate` (ear-clipping sur n-gons concaves), `PokeCenterMode` + `poke_faces_ex`, `inset_faces_individual_ex` (port `bmo_inset.cc` + `shell_v3v3_mid_normalized_to_dist` + `BM_edge_calc_face_tangent`), héritage `material_index`/`smooth` sur les quads latéraux d'`extrude_region`, `recalc_normals_outside` (volume signé centré sur coques fermées + port de `recalc_face_normals_find_index` sur coques ouvertes), `knife_bisect_edges` (sommets exactement sur le plan) + test unitaire.
  - [`crates/aether_bmesh/src/edit.rs`](../crates/aether_bmesh/src/edit.rs) : `extrude_faces_individual` (conforme `bmo_extrude_discrete_faces`, suppression du cap inférieur sur nappe ouverte + préservation `material_index`/`smooth`/UV), `fill_grid_loop_with_offset` (validation stricte fermeture + degré 2), `dissolve_verts_selected` (extraction du cycle externe sans doublon pour sommets intérieurs de valence `>= 3`), nouveaux opérateurs `bisect_plane` (`bmo_bisect_plane.cc`) et `symmetrize` (`bmo_symmetrize.cc`) + test unitaire.
- Créés :
  - [`crates/aether_bmesh/examples/w276_bmesh.rs`](../crates/aether_bmesh/examples/w276_bmesh.rs)
  - [`tests/differential/verify_w276_bmesh.py`](../tests/differential/verify_w276_bmesh.py)
  - [`mapping/w276_bmesh_parity_report.json`](../mapping/w276_bmesh_parity_report.json)
  - [`docs/VALIDATION_W276_BMESH.md`](../docs/VALIDATION_W276_BMESH.md)

## Bugs réels corrigés (vs upstream Blender 5.2.2 LTS)

1. **Triangulation de n-gons concaves** (`aether_geometry::Mesh::triangulate`, `BMesh::triangulate`) : l'éventail naïf depuis `v0` produisait des triangles recouvrants hors du polygone (aire/volume/normales erronés). Remplacé par ear-clipping 2D orienté par normale de Newell (repli éventail uniquement si dégénéré/auto-intersectant).
2. **Inset individuel sur coins concaves et offset uniforme** (`bmo_inset.cc:266-380`, `bmesh_query.cc:1398-1409`, `math_geom_inline.cc:148-157`) : les tangentes de `inset_faces_distance` pointaient vers l'extérieur avec une inversion `dot(e_prev)+dot(e_next) < 0` qui projetait les coins réflexes hors de la face ; absence de `use_even_offset`, `use_relative_offset` et `depth`. Corrigé via `(v1 - v2) × fnrm` + facteur miter `1 / |dot(eno_prev, tvec)|`.
3. **Extrusion de région & extrusion discrète** (`bmo_extrude.cc:42-155`) :
   - `extrude_region` codait en dur `material_index: 0, smooth: false` sur les quads latéraux (hérite désormais de la face source du bord).
   - `extrude_faces_individual` conservait un cap inférieur inversé sur les nappes ouvertes (6 faces au lieu de 5 sur un quad ouvert) et perdait matériaux/smooth/UV.
4. **Dissolution de sommet intérieur** (`dissolve_verts_selected`) : la fusion itérative `dissolve_face_pair` autour d'un sommet de valence `>= 3` pouvait laisser des doublons / arêtes pincées lors de la fermeture de l'anneau. Remplacé par l'extraction directe du cycle orienté de demi-arêtes de frontière hors `vi`.
5. **Recalcul des normales sur coques ouvertes** (`bmo_normals.cc:64-181`) : le volume signé dépendait de l'origine sur les coques ouvertes. Désormais : volume signé centré (invariant par translation) si la composante est fermée, port exact de `recalc_face_normals_find_index` si ouverte.
6. **Validation de fermeture `fill_grid_loop`** : une chaîne ouverte d'un nombre pair d'arêtes n'était pas rejetée. Validation stricte degré 2 + fermeture `cur == start` ajoutée (+ paramètre `offset`).
7. **Coupe `knife_bisect_edges` passant par un sommet existant** : les sommets à distance `<= 1e-9` du plan étaient ignorés, empêchant la division diagonale d'un cube. Corrigé par prise en compte des traversées sur sommet.
8. **Opérateurs BMesh ajoutés** : `poke_faces_ex` (`Median`/`MedianWeighted` conforme `bmesh_polygon.cc:668-690`/`Bounds`, `offset`, `use_relative_offset`), `bisect_plane` (appuyé sur `modal_w2::knife_plane`), et `symmetrize` (`-X/-Y/-Z/X/Y/Z`).

## Résultats différentiels (`w276_bmesh_parity_report.json`)

| Check | Statut | `max_abs_error` | Détails clés |
|---|---:|---:|---|
| `bmesh.triangulate_concave` | PASS | `0.0` | 8v/6f, aire `6.5`, normales exactes |
| `bmesh.triangulate_quad_short` | PASS | `1.240e-07` | 4v/2f |
| `bmesh.triangulate_quad_long` | PASS | `1.240e-07` | 4v/2f |
| `bmesh.inset_l_even_false` | PASS | `6.954e-08` | 12v/7f, coin réflexe intérieur |
| `bmesh.inset_l_even_true` | PASS | `7.604e-08` | 12v/7f, miter exact `(0.8,0.8,0.05)` |
| `bmesh.inset_skew_even_false` | PASS | `1.197e-07` | 8v/5f |
| `bmesh.inset_skew_even_true` | PASS | `7.947e-08` | 8v/5f |
| `bmesh.inset_skew_relative` | PASS | `7.214e-08` | 8v/5f, vol `0.323747` |
| `bmesh.poke_median` | PASS | `6.303e-08` | 5v/4f, vol `0.2` |
| `bmesh.poke_weighted` | PASS | `8.122e-08` | 5v/4f, vol `0.323224` |
| `bmesh.poke_bounds` | PASS | `8.078e-08` | 5v/4f, vol `0.15` |
| `bmesh.extrude_region_cube` | PASS | `3.553e-15` | 12v/10f, vol `12.0`, étanche |
| `bmesh.extrude_discrete_open` | PASS | `2.592e-07` | 8v/5f, mat/smooth conservés |
| `bmesh.extrude_discrete_open.uv_count` | PASS | `0.0` | 5 lignes UV (vs 5 Blender) |
| `bmesh.extrude_discrete_cube2` | PASS | `1.776e-15` | 16v/14f, vol `12.0`, étanche |
| `bmesh.bridge_loops` | PASS | `1.968e-07` | 8v/4f, vol `1.2`, aire Newell |
| `bmesh.bisect_clear_outer` | PASS | `6.210e-07` | 8v/5f, vol `4.196721` vs `4.196722` |
| `bmesh.symmetrize_x` | PASS | `1.170e-06` | 12v/10f, vol `13.6`, étanche |
| `bmesh.symmetrize_neg_x` | PASS | `1.815e-07` | 12v/10f, vol `8.0`, étanche |
| `bmesh.dissolve_edge` | PASS | `1.478e-07` | 9v/3f |
| `bmesh.dissolve_vert` | PASS | `2.670e-07` | 8v/1f (8-gon exact) |
| `bmesh.recalc_closed_two` | PASS | `6.390e-07` | 16v/12f, vol `1.96`, étanche |
| `bmesh.recalc_open_bowl` | PASS | `2.922e-07` | 8v/5f, normales identiques |
| `bmesh.merge_doubles` | PASS | `8.882e-16` | 8v/6f, vol `8.0`, étanche |
| `bmesh.merge_doubles.removed_count` | PASS | `0.0` | `2` sommets soudés |
| `bmesh.knife_diag_cube` | PASS | `0.0` | 8v/8f, vol `8.0`, étanche |
| `bmesh.loopcut_strip.analytic_uv` | PASS | `4.441e-16` | 12v/6f, aire `3.695`, 4 valeurs UV `u` |
| `bmesh.grid_fill_curved.coons_and_open_reject` | PASS | `0.0` | 9v/4f, `center_z = 0.35`, chaîne ouverte rejetée |

## Inventaire `bmesh.modal.other` (refus explicites dans `aether_bmesh`)

- `modal_w2::validate` : `mesh capacity/nonfinite`, `invalid mesh face`
- `modal_w2::loop_cut` : `invalid loopcut fractions or seed`, `seed edge has no faces`, `nonmanifold loopcut edge`, `loopcut reaches nonquad; explicit alternate path needed`, `broken incidence`, `non-orientable strip fractions`, `loopcut vertex budget`, `crossing quad strips`
- `modal_w2::vertex_slide` : `invalid slide factor or rails`, `slide point index`, `slide rail is not incident edge`, `empty rail`
- `modal_w2::knife_plane` : `invalid knife plane`, `zero plane normal`, `edge index`, `knife overlap along polygon boundary requires explicit coplanar context`, `ambiguous knife crossing`, `knife cannot resolve parallel face intersection`, `ambiguous knife cycle`, `knife chord cannot close directed boundary`, `unclosed knife cycle`, `knife cycle budget`, `degenerate knife face`, `knife plane did not intersect geometry`
- `modal_w2::edge_slide` : `invalid edge-slide context`, `slide point index`, `non-incident slide rail`, `slide rail index`, `zero slide rail span`, `active slide vertex not selected`
- `modal_w2::transform_vertex_slide` : `invalid transform.vert_slide context`, `not an incident vertex-slide rail`, `invalid slide point index`, `invalid slide rail index`, `invalid slide rail length`, `active slide vertex not selected`, `nonfinite vert-slide output`
- `edit::fill_grid_loop_with_offset` : `Grid fill requires a closed boundary loop with at least 4 edges`, `Grid fill requires a single closed simple loop (every vertex degree 2)`, `Non-simple boundary loop`, `Grid fill requires a single closed boundary loop`, `Grid fill requires an even closed loop (got N verts)`
- `edit::bridge_selected_edge_loops` : `Select at least two edge loops to bridge`, `Bridge expects exactly 2 selected edge loops (found N)`
- `edit::bisect_plane` : `invalid bisect_plane parameters`, `Zero normal given`
- `edit::symmetrize` : `invalid symmetrize direction '...'`
- `edit::convex_hull_exact` : `Convex hull requires at least 4 vertices`, `Empty point set`, `Degenerate point set`, `Coincident vertices`, `Collinear point set`, `Collinear vertices`, `Coplanar point set`, `Coplanar vertices`, `Need at least 4 extreme vertices`

## Statut honnête et limites restantes (ledger `codex_w2_geometry_ledger.json` non modifié)

- **Couvert en parité numérique bornée (Wave 276)** : `triangulate` (concaves + quads), `inset_individual` (`even`/`relative`/`depth`, concave et biaisé), `poke` (`MEAN`/`MEAN_WEIGHTED`/`BOUNDS` + `offset`), `extrude_region` (géométrie étanche sur cube), `extrude_discrete_faces` (nappe ouverte + cube 2 faces), `bridge_loops`, `loop_cut` (analytique + UV), `bisect_plane`, `symmetrize` (`X`/`-X`), `dissolve_edges`, `dissolve_verts` (sommet intérieur valence 4), `recalc_face_normals` (multi-composantes fermées + coque ouverte), `remove_doubles`, `knife_diag_cube`, `fill_grid_loop` (Coons + rejet chaîne ouverte).
- **Écarts / limites explicites restants** :
  - `bmesh.ops.bevel` n'est pas porté dans `aether_bmesh` (bevel existe uniquement côté `aether_modifiers`, hors périmètre Wave 276).
  - `BMesh::extrude_region` recopie `material_index`/`smooth` depuis la face sélectionnée plutôt que depuis la face adjacente non sélectionnée comme `bmo_extrude.cc:147` (et supprime la face interne sur cube fermé, comme `bpy.ops.mesh.extrude_region_move`).
  - `bmesh.ops.grid_fill` côté Blender attend deux rails ouverts opposés (interpolation barycentrique par défaut) ; `fill_grid_loop_with_offset` remplit une boucle fermée paire unique par surface de Coons (`use_interp_simple`).
  - `bmesh.modal.other` : inventaire des refus explicites fourni ci-dessus, contexte viewport/rip/bevel A6 non couverts ici.
  - `sculpt.brush.*` (`clay_thumb`, `multiplane_scrape`, `snake_hook`, `pose`, `boundary`, `cloth`, `simplify`, `displacement_smear`) : tests unitaires Rust `17/17 PASS`, aucune nouvelle suite différentielle Blender lancée dans Wave 276 (statuts `UNTESTED` du ledger inchangés).
