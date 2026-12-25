# Geometry Nodes: field contexts & zone state

**Reference:** Blender 5.2.2 LTS, executable build hash `d13f752e3b9c`. Do not infer general node parity from a finite fixture suite. The JSON is written only after native and Blender outputs have both been collected.

## Mesure vérifiée (25 décembre 2026)

| Contrôle | Résultat |
|---|---:|
| Tests Rust propres à ce lot | 12 passés, 0 échec, 0 ignoré ; RC 0 |
| Comparaisons Blender ↔ Rust | 522 passées, 0 échec ; RC 0 |
| Valeurs exactement égales | 485 |
| Égales dans la tolérance absolue | 37 |
| Erreur absolue maximale | 9,5367431640625 × 10⁻⁷ (quadrilatère concave) |
| Erreur relative maximale | 1,33363612 × 10⁻⁵ (valeur de coin proche de zéro) |

Dans le run dédié **sans relien**, SHA-256 du binaire : `5d468b8af385705f71aae02cf7f20301b2b97522c13b15468d5197cac702050d`. Lot Blender : 2,73 s ; lot Rust avec démarrage du processus : 0,96 s. Les cas à 16 384 points ont pris 8,35 et 7,72 ms pour le diagnostic Rust, contre 18,17 et 18,51 ms pour construire/évaluer leurs graphes Blender. Ces mesures incluent la préparation des données et ne sont pas un benchmark général de performances.

**Avant/après.** Première exécution : 480/518. Le câblage explicite de la position de recherche a résolu 36 écarts de banc sans modifier le binaire (516/518). Deux divergences natives subsistaient : booléen CORNER→POINT pour un sommet terminant une arête libre, et ordre/réduction f32 pour la variance. Après correction, les 518 cas passent, ainsi qu'une variante à variance seule et trois quadrilatères supplémentaires : 522/522, sans hausse de tolérance. Le JSON conserve les deux derniers cas rouges du précédent checkpoint avec leurs valeurs. Ces nombres ne doivent pas être additionnés entre exécutions.

## Reproduce from the AETHER root after the project PowerShell bootstrap

```powershell
cargo test --target-dir target/codex_nodes_fields -p aether_nodes --test codex_fields
python tests/differential/verify_codex_fields_zones.py
```

To avoid relinking while other agents own the linker, first run `cargo build -p aether_nodes --example codex_fields --target-dir target/codex_nodes_fields`, then `python tests/differential/verify_codex_fields_zones.py --built`. The report records the executed binary's SHA-256. The optional `--reference-only` switch constructs/evaluates the Blender node trees and exits without claiming parity or writing the comparison report. Each run uses a distinct temporary project directory and factory-startup headless Blender. Mesh inputs are specified independently of Blender; the example accepts JSON on stdin and never reads the oracle file. Edge order in Blender is mapped by original endpoints; generated Foreach geometry is compared by vertices **with point attribute values**, undirected edges and oriented polygons up to cyclic start.

## Entry points

- `eval_blender_node`: Attribute Statistic, Evaluate at Index/Domain, Sample Index, Accumulate Field, Sample Nearest and Sample Nearest Surface now accept a real Geometry input. `Domain` identifies where a source expression is evaluated; `Context Domain` and `Context Index` identify the observed output element. Scalar/vector/int/bool inputs and named lookup are supported. Mesh fields need no global scene. `Component=CURVE` identifies a curve table on POINT or CURVE; a typed Instances geometry carries transforms, not the underlying referenced mesh positions.
- `fields::mesh_fields::Context`: typed expression evaluation and direct mesh-domain adaptation. Index is context-dependent; ID falls back to Index. Disjoint/loose vertices and edges have no invented contributor. Mesh BOOLEAN adaptation uses domain-specific any/all incidence rules rather than averaging booleans. Masked vector statistics are componentwise; variances are population variances, and empty selections have a typed zero.
- `capture` creates an opaque identity and separate stored values. Reading the handle after a position edit does not recompute the expression; missing handles supply typed zero. Its reserved storage name is not a named-lookup alias. The mesh schema currently serializes this backing storage as an internal custom attribute.
- `zones::state::{Budget,StateTimeline}`: typed simultaneous feedback, nested repeat with shared work budget, frame snapshots, backward replay and explicit revision invalidation. An already-evaluated start frame forms state zero. Editing the body, seed or time step must call `replace`. A pure deterministic body is necessary for recomputation. No claim about Blender's disk bake, dependencies or cache eviction strategy.
- The serializable NodeTree catalog path accepts `GeometryNodeRepeatOutput` / `GeometryNodeSimulationOutput`, `Body=CatalogValue::Body(tree)`, named `State.<socket>` inputs and `Output=<socket>`. Body Group Input and Group Output sockets use exactly those names. Simulation Frame 1 evaluates the initialization with delta zero. The interpreter supports a checked subset (arithmetic, vector composition, reroute, Set Position, Flip Faces, Triangulate); unsupported opcodes return InvalidInput, never a fallback translation. Use the typed runtime for nested bodies.
- `fields::mesh_fields::foreach::run`: a body receives real isolated geometry, the original source index and input field values. It returns main items and a generated mesh. Main geometry keeps its original connectivity; generated geometry owns new topology and attribute data. POINT, EDGE and FACE are supported. Unselected main items default to typed zero.

## Source / diagnostics

All paths below are relative to the read-only, pinned Blender checkout.

- `source/blender/blenkernel/intern/mesh_attributes.cc`: incident elements for each directed domain conversion and directional BOOLEAN rules. In particular CORNER → POINT starts all boolean destinations true, clears false incident corners and finally clears vertices with **no edge**. An endpoint attached solely to a loose edge is not in that last set.
- `source/blender/blenkernel/intern/geometry_fields.cc`: the ID socket looks up `id` only for POINT and INSTANCE; other domains return their context index. `geometry_component_mesh.cc` and `mesh_normals.cc`: angle-weighted vertex normals, normalized vertex positions for loose vertices, and normalized edge interpolation.
- `source/blender/nodes/geometry/nodes/node_geo_attribute_statistic.cc` and `source/blender/blenlib/BLI_array_utils.hh`: deterministic 1,024-element float32 sum blocks, separate serial float32 population variance. Requesting a Min/Max/Range/Median sorts scalar data before reductions. Vector component arrays sort independently of the vectors used to sum. A 16k case requests all outputs together and a second case only variance/stddev. These are different demand masks, not different tolerances.
- `source/blender/nodes/geometry/nodes/node_geo_accumulate_field.cc`, `node_geo_sample_index.cc`, `node_geo_sample_nearest.cc`, `node_geo_sample_nearest_surface.cc`, `source/blender/blenkernel/intern/mesh_sample.cc`, and `source/blender/blenkernel/BKE_attribute_math.hh`: prefix semantics, source/receiver domains, closest surfaces and interpolation. The Blender probe connects an actual Combine XYZ socket to Sample Position. Setting the hidden socket default by itself leaves implicit Position active and produced misleading reference queries at the origin; unchanged Rust values matched after wiring the intended field.
- `source/blender/blenkernel/intern/mesh_tessellate.cc` and `source/blender/blenlib/intern/math_geom.cc`: the quad rule tests the sign of the dot product of two cross products against the initial 0–2 diagonal, rather than picking the shorter diagonal.
- `source/blender/nodes/intern/geometry_nodes_foreach_geometry_element_zone.cc`: original source indices, per-element geometries, reductions and inherited attributes. For nested simulation, the actual paired-node graph, frame seeks and edited second epoch are the behavioral reference.

## Evidence scope and exclusions

Tests cover one intentionally nonuniform mesh with two triangles, a loose edge and an isolated vertex, a second fixture containing disjoint polylines, an instance table, and an empty source fed into a nonempty result mesh. Every case constructs actual Blender nodes. No visual or scene-wide parity status is assigned. Individual case wall times include graph construction/evaluation (Blender) or input dispatch/evaluation (Rust). Batch timings include startup; a default Rust run also includes Cargo. The 16,384-point seeded case exercises scalar reductions over 3,274 selected points and grouped scans. A nested Simulation-in-Simulation fixture distinguishes each cache at six forward/backward frame requests, then edits the initial state and increment and evaluates the same frames again.

Nearest-surface interpolation supports nondegenerate triangles and the explicit Blender quad diagonal rule (convex, concave-flipped and twisted fixtures), FLOAT, FLOAT_VECTOR, INT and BOOLEAN corner-interpolated values, with a face-domain integer group filter and explicit validity. Polygons with more than four corners are explicitly unsupported by this surface sampler; no arbitrary fan is substituted. Tied nearest IDs are not asserted; the corpus avoids ambiguous geometry where an index matters. Mesh normals with custom normal attributes, mixed or split smooth fans are not verified. Instance normals, complex spline normals, matrix accumulation and other socket families are outside this batch. The curve fixture is ordered poly splines, not a test of spline interpolation. Bounds on depth, geometry size and work can reject a large Blender-valid input.

The new typed context and the contextual catalog dispatch do not retrofit every call to the older scalar `FieldExpr::evaluate_points`. The legacy NodeKind variants that take only that scalar expression still expose their historical point-only contract. The coupled nested-zone and generated/main Foreach proofs use the typed Rust APIs; only the non-nested multi-item Repeat/Simulation circuits are also instantiated through the serializable NodeTree catalog path. This batch does not claim general MCP/.blend import of those nested or Foreach graphs.

Generated mesh joins reject unsupported UV/color/shape-key/group/region combinations rather than silently dropping them. A general automatic importer for nested Simulation zones, mixed component Foreach, anonymous serialization round trips and a general .blend graph importer are not proven. Cloning a mesh preserves capture backing; interoperability of that storage with other applications is not asserted. Previous wave counts are separate from this report.
