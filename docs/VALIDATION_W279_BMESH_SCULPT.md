# Wave 279 — Validation parité `aether_bmesh`, `aether_sculpt`, `aether_physics` contre Blender 5.2.2 LTS

- **Référence** : `C:\Program Files\Blender Foundation\Blender 5.2\blender.exe` (`5.2.2 LTS`, build hash `d13f752e3b9c`)
- **Crates vérifiés** : `aether_bmesh`, `aether_sculpt`, `aether_physics` (`--target-dir target/sub_io_rig`, `--offline`, `#![forbid(unsafe_code)]`, 0 nouvelle dépendance Cargo, 0 avertissement)
- **Tests unitaires Cargo** : **`36/36 PASS`** (`aether_bmesh`: `9/9`, `aether_physics`: `10/10`, `aether_sculpt`: `17/17`)
- **Suites différentielles** :
  - [`verify_w279_bmesh.py`](../tests/differential/verify_w279_bmesh.py) → [`w279_bmesh_parity_report.json`](../mapping/w279_bmesh_parity_report.json) : **`21/21 PASS`, `failed = 0`, `max_abs_error = 2.684e-06`**
  - Régression [`verify_w276_bmesh.py`](../tests/differential/verify_w276_bmesh.py) → [`w276_bmesh_parity_report.json`](../mapping/w276_bmesh_parity_report.json) : **`28/28 PASS`, `failed = 0`, `max_abs_error = 1.170e-06`**
  - [`verify_w279_sculpt.py`](../tests/differential/verify_w279_sculpt.py) → [`w279_sculpt_parity_report.json`](../mapping/w279_sculpt_parity_report.json) : **`18/18 PASS` (`live_blender_stroke = 5`, `cpp_formula_oracle = 13`), `failed = 0`, `max_abs_error = 1.847e-08`**
  - [`verify_w279_physics.py`](../tests/differential/verify_w279_physics.py) → [`w279_physics_parity_report.json`](../mapping/w279_physics_parity_report.json) : **`6/6 PASS`, `failed = 0`, force formula `max_abs_error = 2.962e-13`, multi-frame volume delta (explicit vs Baraff-Witkin CG) = `9.020e-02`**

## Fichiers créés et modifiés

- **`aether_bmesh`** :
  - Créé : [`crates/aether_bmesh/src/bevel.rs`](../crates/aether_bmesh/src/bevel.rs) — port pur Rust de `bmesh/tools/bmesh_bevel.cc` (`BevelOffsetType::{Offset, Width, Depth, Percent, Absolute}`, `BevelAffect::{Edges, Vertices}`, `segments`, `profile`, `clamp_overlap`, solveur de cordes superellipse, `M_NONE`/`M_POLY`/`M_TRI_FAN`/`M_ADJ`, `make_cube_corner_adj_vmesh`, `adj_vmesh` avec `do { cubic_subdiv } while` + `interp_vmesh`).
  - Modifié : [`crates/aether_bmesh/src/lib.rs`](../crates/aether_bmesh/src/lib.rs) — exposition de `pub mod bevel;`, correction de l'héritage `material_index`/`smooth` des quads latéraux d'`extrude_region` depuis la face adjacente non sélectionnée (`bmo_extrude.cc:128-155`), mise à jour du test unitaire correspondant.
  - Modifié : [`crates/aether_bmesh/src/edit.rs`](../crates/aether_bmesh/src/edit.rs) — ajout de `grid_fill_rails` (`bmo_fill_grid.cc`) supportant 2 rails ouverts opposés + décomposition d'une boucle fermée paire via `span`/`offset`, `use_interp_simple = false` (`transform_point_by_tri_v3` + `ortho_basis_v3v3_v3`) et `true` (`barycentric_weights_v2_quad`).
  - Créé : [`crates/aether_bmesh/examples/w279_bmesh.rs`](../crates/aether_bmesh/examples/w279_bmesh.rs)
- **`aether_sculpt`** :
  - Modifié : [`crates/aether_sculpt/src/brushes_w274.rs`](../crates/aether_sculpt/src/brushes_w274.rs) — alignement de `PoseDeformType::ScaleTranslate` sur `calc_scale_from_grab_delta` (`sculpt_pose.cc:2017-2026` : `L / (L - d_proj)`) et ajout du facteur `CLOTH_SOLVER_DISPLACEMENT_FACTOR = 0.6` dans `apply_cloth_dab` (`sculpt_cloth.cc:279,1396`).
  - Créé : [`crates/aether_sculpt/examples/w279_sculpt.rs`](../crates/aether_sculpt/examples/w279_sculpt.rs)
- **`aether_physics`** :
  - Modifié : [`crates/aether_physics/src/cloth_pressure.rs`](../crates/aether_physics/src/cloth_pressure.rs) — ajout de `compute_cloth_pressure_forces_with_volume` (`SIM_mass_spring.cc:621-699`, terme de Boyle `init_vol / vol - 1` borné à `|P| + 200.0`) et `compute_cloth_sewing_forces` (`SIM_mass_spring.cc:394-412` + `implicit_blender.cc:1769-1827`, `k_tension = tension / (avg_len + FLT_EPSILON)`, `max_sewing == 0.0` illimité).
  - Créé : [`crates/aether_physics/examples/w279_physics.rs`](../crates/aether_physics/examples/w279_physics.rs)
- **Harnais & rapports** :
  - [`tests/differential/verify_w279_bmesh.py`](../tests/differential/verify_w279_bmesh.py), [`mapping/w279_bmesh_parity_report.json`](../mapping/w279_bmesh_parity_report.json)
  - [`tests/differential/verify_w279_sculpt.py`](../tests/differential/verify_w279_sculpt.py), [`mapping/w279_sculpt_parity_report.json`](../mapping/w279_sculpt_parity_report.json)
  - [`tests/differential/verify_w279_physics.py`](../tests/differential/verify_w279_physics.py), [`mapping/w279_physics_parity_report.json`](../mapping/w279_physics_parity_report.json)

## Bugs réels corrigés (vs upstream Blender 5.2.2 LTS)

1. **`BMesh::extrude_region` (`bmo_extrude.cc:128-155`)** : les quads latéraux héritaient du `material_index`/`smooth` de la face sélectionnée (`mat=9`) au lieu de la face adjacente non sélectionnée partageant l'arête de bord (`mats=[2,4,3,5]`, confirmé contre Blender 5.2.2 LTS). Corrigé avec repli sur la face source uniquement sur nappe ouverte.
2. **Table `CIRCLE_FULLNESS` et boucle `adj_vmesh` (`bmesh_bevel.cc:7869-7881, 5138-5140`)** : `circle_fullness[1]` était `0.562` au lieu de `0.559` (et indices `2..4` décalés) ; la subdivision Catmull-Clark de `adj_vmesh` utilise `do { cubic_subdiv } while (seg < nseg)` (une passe `2 -> 4 -> interp(2)` même pour `segments = 2`), réduisant l'erreur de sommet sur `bev_v1_s2` de `6.689e-03` à `9.417e-08`.
3. **Orientation topologique et arcs de profil dans `bevel.rs`** : correction de `mesh_vert_canon` (`bmesh_bevel.cc:4418-4427`), inversion `v_prev`/`v_next` (`leftv`/`rightv`) lors de la reconstruction des faces, émission des sommets intermédiaires d'arc `1..seg` pour soudures/coins ouverts/vertex-bevel, et orientation topologique des bandes d'arêtes depuis les demi-arêtes voisines pour garantir `watertight = true` même sur cube clampé à aire nulle (`bev_cube_clamp`).
4. **Absence de `grid_fill` 2-rails dans `aether_bmesh`** : ajout de `grid_fill_rails` aligné à `~1e-7` sur Blender 5.2.2 LTS pour `use_interp_simple = false` (barycentrique `transform_point_by_tri_v3`) et `true` (`barycentric_weights_v2_quad`).
5. **`aether_sculpt` (`brushes_w274.rs`)** : `PoseDeformType::ScaleTranslate` utilisait `len1 / len0` + translation additive au lieu de `L / (L - d_proj)` (`sculpt_pose.cc:2017-2026`) ; `apply_cloth_dab` appliquait un facteur de relaxation PBD de `1.0` au lieu de `CLOTH_SOLVER_DISPLACEMENT_FACTOR = 0.6` (`sculpt_cloth.cc:279,1396`).
6. **`aether_physics` (`cloth_pressure.rs`)** : absence du terme volumétrique de Boyle (`init_vol / vol - 1` borné à `|P| + 200.0`) et d'une fonction de forces de couture linéaire (`k_tension = tension / (avg_len + FLT_EPSILON)`, `max_sewing == 0.0` illimité) ; `w279_physics` corrige aussi la convention de masse par sommet (`mass = 1.0`, `SIM_mass_spring.cc:194`).

## Résultats différentiels

### `aether_bmesh` — `w279_bmesh_parity_report.json` (`21/21 PASS`, `max_abs_error = 2.684e-06`)

| Check | Verts (R/B) | Faces (R/B) | `v_err` | `area_err` | `vol_err` | Watertight (R/B) | Statut |
|---|---:|---:|---:|---:|---:|---:|---:|
| `bev_cube_offset` | 24/24 | 26/26 | `1.192e-08` | `2.836e-07` | `4.959e-08` | T/T | PASS |
| `bev_cube_width` | 24/24 | 26/26 | `3.818e-08` | `4.561e-07` | `1.174e-07` | T/T | PASS |
| `bev_cube_depth` | 24/24 | 26/26 | `4.284e-08` | `8.517e-07` | `2.360e-07` | T/T | PASS |
| `bev_cube_percent` | 24/24 | 26/26 | `2.384e-08` | `4.367e-07` | `1.678e-07` | T/T | PASS |
| `bev_cube_clamp` | 24/24 | 26/26 | `5.960e-08` | `9.450e-07` | `4.768e-07` | T/T | PASS |
| `bev_cube_s2_p05` | 56/56 | 54/54 | `4.976e-08` | `1.532e-06` | `1.046e-07` | T/T | PASS |
| `bev_cube_s3_p05` | 96/96 | 98/98 | `7.493e-08` | `2.187e-06` | `2.835e-07` | T/T | PASS |
| `bev_cube_s4_p05` | 152/152 | 150/150 | `7.972e-08` | `1.171e-06` | `1.152e-07` | T/T | PASS |
| `bev_cube_s2_p025` | 56/56 | 54/54 | `5.166e-08` | `9.357e-08` | `7.995e-08` | T/T | PASS |
| `bev_cube_s2_p075` | 56/56 | 54/54 | `5.283e-08` | `2.684e-06` | `2.228e-07` | T/T | PASS |
| `bev_corner3_s1` | 13/13 | 10/10 | `1.192e-08` | `4.379e-08` | `1.931e-08` | T/T | PASS |
| `bev_corner3_s2` | 20/20 | 15/15 | `1.042e-07` | `8.622e-07` | `7.960e-08` | T/T | PASS |
| `bev_v1_s1` | 10/10 | 7/7 | `1.192e-08` | `9.744e-09` | `5.364e-10` | T/T | PASS |
| `bev_v1_s2` | 14/14 | 9/9 | `9.417e-08` | `1.399e-07` | `1.858e-09` | T/T | PASS |
| `bev_vall_s1` | 24/24 | 14/14 | `1.192e-08` | `8.757e-07` | `4.292e-09` | T/T | PASS |
| `bev_open_fold_s1` | 8/8 | 3/3 | `0.0` | `1.210e-08` | `0.0` | F/F | PASS |
| `bev_open_sheet_v_s2` | 6/6 | 1/1 | `1.192e-08` | `1.221e-07` | `0.0` | F/F | PASS |
| `gf_rails_bary` | 9/9 | 4/4 | `5.453e-08` | `1.179e-07` | — (ouvert) | F/F | PASS |
| `gf_rails_simple` | 9/9 | 4/4 | `2.384e-08` | `4.609e-08` | — (ouvert) | F/F | PASS |
| `gf_closed_span_off` | 9/9 | 4/4 | `2.384e-08` | `3.659e-08` | — (ouvert) | F/F | PASS |
| `extrude_region_side_mat_smooth` | 12/12 | 10/10 | `0.0` | — | `3.553e-15` | T/T | PASS |

### `aether_sculpt` — `w279_sculpt_parity_report.json` (`18/18 PASS`, `max_abs_error = 1.847e-08`)

- **5 checks `live_blender_stroke`** (exécutés en headless dans Blender 5.2.2 LTS via `bpy.ops.ed.undo_push` + `temp_override(area, region, space_data, region_data)` + vue orthographique) : `Clay` (`moved=44, dz=+0.0990`), `ClayStrips` (`moved=45, dz=+0.0206`), `Thumb` (`moved=37, dx=+0.1767, dz=0.0`), `SurfaceSmooth` (`moved=30, center_dz=-0.2382`), `Cloth` (`Drag` `moved=37, dx=+0.0549` + `Inflate` `moved=37, dz=+0.0549`).
- **13 checks `cpp_formula_oracle`** (vérification numérique contre les équations exactes de `editors/sculpt_paint/mesh/*.cc`) : `Clay` (`3.36e-13`), `ClayStrips` (`3.47e-18`), `Thumb` (`4.82e-13`), `SurfaceSmooth` (`4.86e-13`), `EnhanceDetails` (`3.48e-13`), `TopologyRake` (`4.32e-13`), `TopologyRelax` (`4.67e-13`), `SmoothMask` (`1.85e-08`), `DisplacementSmear` (`4.87e-13`), `Pose` (`3.16e-13`), `Boundary` (`7.47e-13`), `Cloth` (`0.0`, pins + PBD `0.6`), `Simplify` (`161v/280f, splits=112`).

### `aether_physics` — `w279_physics_parity_report.json` (`6/6 PASS`)

- `physics.pressure.force_conservation_and_scaling` : PASS (`0.0`)
- `physics.pressure.open_quad_exact_force` : PASS (`0.0`, `total_fz = 12.0`)
- `physics.pressure.boyle_volume_term` : PASS (`2.962e-13`)
- `physics.pressure.live_multiframe_sign_and_scaling` : PASS (`blender_p3_f6_vol = 8.848267` vs `rust_p3_f6_vol = 8.758068`, delta `9.020e-02` m³ — Euler symplectique explicite vs solveur implicite CG Baraff-Witkin de Blender ; signes `+P`/`-P`, identité `0`, et monotonicité `factor=2 > factor=1` tous validés)
- `physics.sewing.force_formula_and_zero_unlimited` : PASS (`1.172e-13`, `sf_2 = 2.0`, `sf_20 = sf_0 = 19.999996821086` = `15.0 / (0.75 + FLT_EPSILON)`)
- `physics.sewing.live_blender_clamp_and_pins` : PASS (`0.0`, Blender `gap`: `sew_2 = 0.816361`, `sew_20 = sew_0 = 0.356623`, pins immobiles)

## Limites honnêtes restantes

- **`aether_bmesh::bevel`** : couvre `OFFSET`/`WIDTH`/`DEPTH`/`PERCENT`/`ABSOLUTE`, `clamp_overlap`, `segments >= 1`, `profile`, `Edges` et `Vertices`, coins 3-arêtes et nappes ouvertes ; les miters avancés (`ARC`/`PATCH`), profils personnalisés (`CurveProfile`), préservation UV/attributs de couture (`mark_seam`/`mark_sharp`/`harden_normals`) et `vmesh_method='CUTOFF'` ne sont pas encore portés.
- **`aether_bmesh::edit::grid_fill_rails`** : requiert des rails opposés de même longueur (pas encore d'expansion automatique `BM_edgeloop_expand` sur longueurs inégales).
- **`aether_sculpt`** :
  - `SculptBrush::ClayStrips` dans `apply_sculpt_stroke_with_hardness` (`lib.rs:543`) utilise encore une projection plane simplifiée ; seule la fonction dédiée `apply_clay_strips_dab` implémente fidèlement `clay_strips.cc`.
  - Les vérifications `live_blender_stroke` portent sur le signe/direction/nombre de sommets déplacés (les échelles internes de pression/overlap/spacing du pipeline `PaintStroke` Blender ne coïncident pas bit-à-bit avec un dab unitaire isolé). Dans Blender 5.2.2 LTS headless, `Boundary` a renvoyé `moved = 0` (`NaN` sur raycast tangentiel à `0.95`) ; `TopologyRake` (BMesh Dyntopo), `DisplacementSmear` (Multires CCG), `EnhanceDetails`, `SmoothMask` et `Simplify` sont validés via `cpp_formula_oracle`.
- **`aether_physics`** : la comparaison multi-frames de volume (`9.020e-02` m³ à `f=6` pour `+3 Pa`) oppose un pas symplectique explicite à ressorts d'arêtes au solveur implicite CG Baraff-Witkin complet de Blender (cisaillement/flexion/amortissement). Le gradient hydrostatique (`fluid_density`) et les groupes de sommets de pression (`vgroup_pressure`) ne sont pas encore modélisés.
