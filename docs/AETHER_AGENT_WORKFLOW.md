# AI perception and correction workflow for AETHER

Goal: use real Blender for geometry/materials/simulation/rendering, and use structured AETHER evidence to identify and repair specific defects without blindly altering the whole asset. A render is useful for taste, composition and appearance; coordinates and measured geometry are useful for causality and verification. Neither alone is a universal aesthetic judge.

## Connection choices
1. For a saved .blend under the AETHER workspace, use `blender.perception.capture` for direct bounded inspection, `blender.perception.audit` for compact Rust mesh diagnostics, and `blender.perception.compare_pair` for two actual surfaces.
2. For iterative work on a disposable saved copy, open `blender.perception.session_open` with allow_repair=true only if deliberate; use session_capture, session_sample_frames, session_deformation, session_trace_modifiers and session_repair. Close never saves the original.
3. For live work in Blender, install the explicitly selected AETHER extension ZIP, start read-only in the AETHER sidebar, copy local connection JSON, call live_connect on the local MCP. Use live_capture. If the owner explicitly enables bounded live repairs, live_repair is available. Do not expose the token or treat disconnect as a save. GUI timer behavior remains an important end-user validation.

## Evidence contract
- Scope: identify object by session UID or exact name, source/evaluated, current frame, coordinate system and units.
- Use small relevant pages, not full scene dumps. Session UID is per Blender process, snapshot UUID per batch, and element indices only meaningful in that geometry snapshot. A matching ordered topology signature gives index correspondence, not persistent source lineage.
- State uncertainty accurately: measured coordinate, nearest surface, face index, ratio, graph wiring, rendered pixels and artistic judgments are different levels of evidence. A Blender ray-cast face index is not automatically an evaluated face ID; use nearest-surface evidence within an explicit stage. BVH contact sample positions approximate; exact clearance on non-intersecting surfaces is separate from signed volume or containment.
- Do not assume open borders, UV stacking, asymmetric forms, bright colors, object intersections or unusual geometry are wrong without the design intent. Ask or use explicit asset profile thresholds.
- Never claim arbitrary node graphs are evaluated by merely tracing wires; direct UV→texture coordinates only, complex mappings and shader filtering need actual Blender evaluation/renders.
- A changed particle source setting is not the same as a converged simulation. Reinspect relevant frames/cache state.

## Iteration loop
1. Read scene.list; choose object or small region. Get source/evaluated counts, modifier stack, relevant material slot, frame and camera.
2. Localize: read mesh.page / mesh.components / mesh.neighborhood / mesh.nearest / curves.page / curves.attachment / particles.page / particles.summary / instances.page / pointcloud.page / mesh.attributes / mesh.weights / rig.page / shape keys and material graph as appropriate.
3. Diagnose: compact audit with explicit expect_closed and scale-aware tolerances, mesh.self_intersections, mesh.uv_overlaps, texture image/UV queries, pair clearance, deformation between specified frames. Get camera.project or camera.raycast_pixels when connecting a numerical issue to the image.
4. Choose correction: smallest source element(s), old value, expected state hash(es), target value, magnitude limit and conditions. Source/eval must not be conflated. Preserve nearby elements and unrelated assets. If an evaluated issue cannot map to source, observe modifier prefixes in an ephemeral session or request the correct source representation; do not guessed-edit.
5. Repair only through typed allowed operations with correct signatures; vertex, component, strand, material socket, generated/packed float pixels, non-Basis relative shape key, selected source emitter properties. User must explicitly enable live repair. Unverified or unsupported topology-changing operations remain separate workflows.
6. Reevaluate actual Blender, repeat diagnostic query on same stage and compare before/after. Verify other elements/parameters unchanged and intended threshold satisfied. If timeout, stale hashes or mismatch, re-inspect, do not resend blindly. For aesthetic decisions also capture multiple appropriate views; geometry-only cannot judge texture likeness.

## Example: organic Kagune-like appendage
- Find mesh components/connected regions, compare source and evaluated topology.
- Local geometry: open borders only if design requires closed, self-intersecting nonadjacent facets, duplicate vertex sets, degenerate edges/faces, bad normals and local shape defects. Query exact face neighborhood and IDs.
- Texture: each face material slot, corner UV coordinates, image pixel values when directly mapped, upstream graph trace for noise/bump/roughness. Film/preview to judge flesh detail; don't confuse texture buffer values with shader output.
- Animation: check frame rest vs extremes; compare local edge/area ratio, world position, collisions with body using pair clearance. Preserve rig and non-target topology.
- Choose precise source correction only where provenance is known.

## Example: eyelashes or hair
- For Curves, examine each strand index, root/tip, point coordinates/radius, world length and surface binding. For mesh eyelashes, inspect disconnected components and exact vertex IDs.
- Test root against actual bound eyelid surface, set explicit small allowed unsigned distance; check zero-length or invalid points. Evaluate pose frames to catch root separation.
- Repair a specific strand by translating its selected points uniformly, verify shape and other points unchanged; if a lash is a mesh island use component movement.
- Use projection/nearest scene query to connect visible offending lash to the scoped geometric ID. Evaluate rendering for shape, density, silhouette, highlights.

## Example: particles/fx
- Query source emitter properties separately from evaluated particle state. Observe actual alive count, positions, velocities, bounds, explicit speed outliers, instances and point-cloud points at known frames.
- Change only one approved source emitter parameter through the exact settings fingerprint; evaluate relevant frames after, compare actual outcomes. Uncached/discontinuous simulations are not guaranteed deterministic.
- Geometry Nodes graphs expose real modifier inputs and links, not synthesized per-element execution lineage.

## Example of evidence and a repair
```json
{"method":"curves.attachment","object_name":"Eyelashes","stage":"source","limit":16,"max_distance_world":0.001}
```
For a floating root, request curves.page with include_signature=true for the same selected source object. Convert the observed nearest world position to source local coordinates using the object's world matrix. Supply the selected curve index, old local root, desired local root, expected topology and position fingerprints, and small world displacement cap. Verify after in the same session using attachment and curve pages. If the source surface is not explicitly bound, report unavailable rather than guessing.

## Release notes
Latest tested extension is in target/mistral_supervisor/aether_live_perception_1_0_8.zip. Full API/evidence in docs/AETHER_HYBRID_PERCEPTION.md. Manifest with SHA256 in target/mistral_supervisor/AETHER_HYBRID_RELEASE_MANIFEST_1_0_8.json. Current live integration has headless tests with real Blender main-thread callback and actual Rust MCP, not end-user GUI confirmation. Keep original project and do not save changes except by user-directed workflow.


## Locate, see, measure, correct, verify (1.0.8)
1. Discover exact requests with `blender.perception.methods` (e.g. `{"name":"mesh.qa"}`). Choose open/closed/hair/generic according to the asset's intent, then use `mesh.qa`, `mesh.topology_report`, `mesh.material_audit`, `mesh.edge_profile`, `scene.nearby` and targeted pages; keep snapshot/session/element identities together.
2. For a saved disposable asset, locate the suspected defect in world coordinates, then request:
```json
{"blend_relative":"tests/ref_cube_522.blend","spec":{"object_name":"Cube","view":"front","width":160,"height":120,"samples":2,"world_points":[[0,-1,0]],"visibility_grid":[8,8]}}
```
Call `blender.perception.render_review`. The MCP result contains real `image/png` image content plus the report with camera matrix and pixel coordinates. Zoom with `focus_world` and `extent_world`; inspect several predefined views. A sample that is occluded or outside frame is not proof of an invisible flaw. The review camera and studio lights may differ from the original render, and the geometric grid is not render segmentation.
3. Link a diagnosis to exact object/element IDs and source/evaluated stage. Do not equate render pixels, evaluated faces and source vertices when modifiers change topology. Use a matching repair fingerprint only for source elements in the same disposable session or explicitly repair-enabled live bridge. Inspect postconditions, original unaffected data, and new view. Report unresolved subjective shape/material quality instead of inventing a numeric guarantee.


For pixel-accurate selected-object membership, set `target_mask:true` in a Cycles review. A second PNG follows the beauty image; inspect `target_mask.projected_point_membership` and `bounding_box_pixels_inclusive_top_left`. A rendered selected-object pixel does **not** prove that an arbitrary world point on that object is the visible surface; also check geometric occlusion and raycast depth. The actual object mask is binary, and not a transparency matte. It is useful for detecting visible regions, comparisons and occlusions without mistaking background for the target.


### Durable local copy and visual verification
After verifying a bounded edit in the repair-enabled disposable child, explicitly call `blender.perception.session_export_copy` with `{"session_id":"<current session>","confirm_copy":true}`. Do not send an output filepath. The returned `blend_relative` is the new local checkpoint. Reopen or use one-shot capture on that copy, compare source/evaluated pages and signatures, and render it using the same fixed focus/extent/view as the source for before/after comparison. Scope IDs by new session; verify corresponding ordered topology and intended data, not cross-session object UID equality. Do not treat successful save as visual validation. Dirty image edits require explicit lossless packing before export, rather than silently losing a buffer. External dependencies remain external; the checkpoint is not a self-contained distribution bundle.


For dirty generated/packed float images repaired in a disposable session, capture `material.image_state` again, then request `session_repair` with `params:{"kind":"image_pack","object_name":"<object>","slot":0,"node_name":"<Image Texture node>","expected_signature":"<current image_signature>","confirm_pack":true}`. This explicit operation embeds the selected buffer and checks unchanged full signature. Export a copy and reopen to verify signature/pixels; do not assume all external assets are packed. If verification fails and session is quarantined, discard it instead of exporting.

For real rendered material/shape investigation, set `surface_pixels` along with `target_mask:true` in `render_review`. Sample a suspected bump or texture defect pixel, compare actual Cycles world position, depth, shading normal, render UV and diffuse/glossy colors. Combine with structural geometry and material-graph diagnostics. Compare fixed view/extent and same pixel under controlled lighting; different surface position or pass sampling may explain apparent changes. Neither an AOV pass nor a geometric ray is a guaranteed source-face ID.

The `nearest_mesh_face_candidate` links a rendered surface pixel to a scoped evaluated face candidate, its vertices and material slot, plus world distance and shading/geometric normal angle. Use it as a lead to inspect the mesh and shader. Only use a source candidate after checking its correspondence, current source fingerprint and actual intended edit; never treat it as an exact ID pass or persist the review snapshot UID into another session.

For hair/eyelashes, `surface_samples` returns a nearest curve segment candidate with IDs, centerline distance, local radius and competing strand distance. A source candidate is available only under explicit safe topology/transform assumptions and no near tie. Inspect the matching `curves.page` source data and fresh signatures before using bounded strand repair. If overlap is ambiguous, ask for another view or trace the strand geometry; do not guess a source index.

For actual shader input values, use `shader_probes` in a Cycles review with `target_mask:true` and `surface_pixels`. Example `[{"slot":0,"node_name":"Principled BSDF","input_identifier":"Roughness"}]`. Read the aligned `shader_probe_values` per pixel and material probe ID. A linked value is real AOV evaluation at the shading point, not just the input default, but may be from an otherwise unused branch. For repair, only an explicitly allowed unlinked numeric socket can be edited. Capture its current `material.socket_state`, use exact signature and bounded desired change, export new local copy and remeasure the same pixel. Linked procedural graphs require a different typed operation or manual review; never overwrite a link by editing its hidden default.
