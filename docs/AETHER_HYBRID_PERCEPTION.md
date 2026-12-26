# AETHER Hybrid Perception — Blender 5.2.2

Architecture: preserve Blender's official C/C++ geometry/evaluation/rendering engine; keep AETHER Rust for deterministic analytical tooling, structured reports, bounded queries and correction verification. The existing independent Rust port remains intact. No edits to installed Blender or user .blend assets are required.

## Read-only capture API (official Blender)
Run:
```powershell
& "C:\Program Files\Blender Foundation\Blender 5.2\blender.exe" --background --factory-startup --disable-autoexec --python-exit-code 1 "<input.blend>" --python blender_adapter/perception_cli.py -- "<requests.json>" "<new-report.json>"
```
The report path must not exist. Explicit batch of 1–64 read-only requests, 1 MiB request, 1 MiB per response, 4 MiB data budget per batch. No arbitrary Python, no saves, no network. Use exact object_name or session-scoped object_uid. IDs are session UUID + snapshot UUID + object UID + stage/domain/index; index is not durable across topology edits or reopened sessions. Source is authored data, evaluated is actual Blender dependency-graph output; not assumed to have same element count/identity.

Methods:
- scene.list: object names, types, UID, parent, matrix, modifier stack.
- mesh.page: source/evaluated, vertex/edge/face/corner; positions local/world, normals local, connectivity, face material index, UV corner values, optional ordered topology and position signatures.
- curves.page: actual Curves strands, root/tip, point coordinates/radius, world length, surface UV, scoped individual IDs, zero/one-point/zero-length issues.
- curves.attachment: nearest point and face of the actual bound world-volume surface; unsigned root-to-surface distance relative to caller threshold, not proof of binding/inward-outward/quality.
- material.page: material slots, node/link/socket IDs, bounded defaults and texture metadata; disconnected Surface link warning.
- mesh.attributes: source/evaluated typed point/edge/face/corner attributes.
- mesh.weights: source per-vertex group weights.
- rig.page: rest/pose matrices and heads/tails, hierarchy and constraints.

Example:
```json
[
  {"method":"scene.list","limit":32},
  {"method":"mesh.page","object_name":"Cube","stage":"evaluated","domain":"face","offset":0,"limit":8},
  {"method":"mesh.page","object_name":"Cube","stage":"source","domain":"vertex","include_topology_signature":true,"limit":16}
]
```
Compare same-session vertex pages with equal ordered topology signatures using aether_perception.diff.compare_mesh_pages. This establishes index correspondence, not persistent identity. Explicit source-vertex repair helper requires exact position and topology hashes, same session, expected old coordinates and world displacement cap; verifies all other source coordinates unchanged, rolls back on error, never saves, and is not exposed by read-only capture. Shared/linked/shape-key/modifier meshes are rejected by this initial repair helper.

## Local Rust analytical sidecar
The audit_input helper writes explicit bounded full geometry to a local JSON file (not an LLM prompt). Rust hybrid_mesh_audit example ingests it, reports structural diagnostics, open/nonmanifold/winding/duplicate-face-set issues (boundary conditional on requested closed asset), UV counts/nonfinite, projected area/edge length metrics and topology. Coordinates in Blender world units; scale_length reported. Exact aesthetic judgments remain visual; no automatic claim that all flaws are found.

## Verified synthetic evidence (2026-12-26)
- Actual Blender 5.2.2 d13f752e3b9c with source + evaluated bevel, 11 capture checks.
- Four individual eyelashes, 11 points; zero-length strand detected, strand 3 root is 0.02 world units outside 0.001 surface threshold and nearest face index 0.
- Real tube point 4 changed only, 0.025 world displacement, unchanged fingerprinted ordered topology, restored to no detected movement. No user scene edited.
- Safe source repair fixture with nonuniform object scale: one vertex changed, stale request and insufficient movement budget rejected, exact original position fingerprint restored.
- Attribute/weights/armature fixture 6 checks.
- Official Blender mesh snapshots + Rust collision proof: before 52 intersecting triangle pairs, after 0 and exact 0.25 separation (pre-contact samples approximate).
- Full local Rust audit of open tube: 60 vertices, 48 quads and 24 boundary edges when closed surface requested. UV report clean.
- Rust geometry unit suite 32/32 including scoped topology, UV and projected-area/edge checks.

Detailed evidence under target/mistral_supervisor/hybrid_* reports/logs. Feature coverage is bounded; native Blender user interface and modeling operations remain official Blender. Production live add-on integration, richer surface/texture diagnostics, per-element lineage for topology-changing edits and actual multi-frame correction workflows remain work in progress.

## Added perception layers verified 26 Dec (continued)
- mesh.nearest / mesh.neighborhood / mesh.shape_keys: closest evaluated face and coordinates, edge-adjacent faces, authored morph-key deltas with relative key.
- material.image_samples: bounded zero-based bottom-left already-loaded image pixel buffer samples; geometry_nodes.page: actual graph wiring and modifier property inputs; material.trace: upstream shader wiring with explicit group boundaries.
- particles.page: actual evaluated legacy particle state, world position, velocity, orientation, age and size; pointcloud.page: point position and radius; instances.page: dependency graph instance transform, parent and source identity, scoped persistent path.
- camera.project and camera.raycast_pixels: two-way world/full-frame camera pixel correspondence and geometric occlusion. Does not account for shader transmission or raster/render visibility; ray_cast face index is explicitly not assumed to be evaluated face ID.
- mesh.uv_overlaps: positive-area UV triangle overlaps with UDIM coordinates and explicit scan budget; stacking may be intentional. mesh.self_intersections: nonadjacent triangle pairs from Blender BVH, bounded blocks, excludes shared-vertex/same-face and does not guarantee coplanar contacts.
- mesh.texture_corners: direct flat UV mapping to containing image texel, exact corner/vertex/face association and buffer values; refuses transformed/vector graphs rather than fabricating true shader output. Dynamic session/live capture supports latest Python methods.

## Native MCP endpoints (AETHER Rust)
```text
blender.perception.capture
blender.perception.audit
blender.perception.session_open
blender.perception.session_capture
blender.perception.session_sample_frames
blender.perception.session_repair
blender.perception.session_close
blender.perception.live_connect
blender.perception.live_capture
blender.perception.live_repair
blender.perception.live_disconnect
```
One-shot capture/audit and persistent session paths accept explicit project-relative .blend files, canonically contained in the workspace; no arbitrary Python or source save. Audit passes a bounded full mesh internally to Rust; AI gets compact issue lists/counts plus bounds, not raw mesh data. A closed surface expectation is caller-controlled. Persistent session opens an unsaved child scene, default read-only. Same session enables comparing snapshot geometry and exact scoped indices. Pass allow_repair=true only for explicit disposable copy workflow. Session repair params kind="vertex" (default) or "strand": both require matching hashes and original positions, explicit displacement cap, verify only intended points changed. Close does not save. Animation samples explicit sorted frames in the child then restores starting frame. Local add-on bridge starts only on user action in Blender's AETHER sidebar, uses loopback with a random token and main-thread Blender calls. User must choose read-only or confirm controlled live repairs, which are limited and never save automatically.

Current extension package is stored under target/mistral_supervisor/aether_live_perception_*.zip. Choose latest **verified** release according to tests; do not install automatically into the user's session. Start read-only; copy connection JSON through the explicit panel button, pass port and token to live_connect locally (do not publish token). Live tests to date manually pump main-thread callback in real headless Blender; GUI timer and user installation not yet directly validated. The optional package includes Python perception modules, Rust MCP is in the project.

## More real evidence
- Particle fixture: 5 alive particles, translated world emitter; actual point cloud3 and collection instance1, all paginated.
- Real frame 1→9 translation2: all8 evaluated vertices world movement, no local movement, frame5 restored, tested through STDIO/HTTP persistent MCP.
- Morph key precise relative delta0.125, nearest face and 4 edge-sharing neighbors; source/eval attributes, group weights, two linked bones.
- UV overlap fixture 2 triangle pairs, area1, adjacent edges not errors, then separated UDIMs zero. Self-intersections one nonadjacent crossing before and zero after.
- Direct texture corner fixture maps four source corner UVs to 2×2 known image pixels, graph transform refused. Procedural noise→math→Roughness trace 3 nodes/2 links. GN 2 nodes/1 link, modifier Amplitude .25.
- Real lash correction: selected curve index1, exactly points3/4/5 moved uniformly, root enters tolerance, other strand unchanged, length conserved within float precision, stale rejected. Verified STDIO and HTTP, then live packaged MCP on disposable scene.
- Visual synthetic Cycles proof: world defect center projects to pixel(240.268,128.894), nearest tube face311, distance .231239 world units from center to surface. Annotated image under target/mistral_supervisor/hybrid_visual_probe_diagnostic.png. This is diagnostic demonstration, not production kagune art.
- Live client tested with wrong token rejected, read-only respected, explicit bounded correction and exact restore, distinct UUIDs across server start. Latest package **1.0.4** tested via packaged live strand correction.
- Compact audit via actual MCP STDIO & HTTP: official open tube60v48f, expected-closed24 boundary edges, open-allowed 0 boundary warnings, UV clean, raw geometry not returned, original fixture untouched.
- Dense synthetic benchmark in-process (not image performance comparison): 40,401 verts / 40,000 faces and 5,000 strands. 32 face query ≈1.73ms/18.7KB; 16 strand page ≈1.60ms/20KB; vertex page64 plus full topology+position signature ≈37.6ms/21.6KB; 8 nearest queries ≈63ms/3.15KB. Full positions+faces alone 2.48MB. Hardware/load and mesh complexity affect timings.

## Latest quality/correction layer
- mesh.uv_overlaps: bounded positive-area UV triangle overlap detection, intentional stacking not inherently wrong; actual stacked faces0/1 area1, adjacent UDIMs zero.
- mesh.self_intersections: nonadjacent triangle intersection pairs, exact Blender BVH callback; shared-vertex/coplanar edge cases not claimed, centers contextual only. Fixture one crossing then zero.
- mesh.components: connected islands with scoped component index, world bounds and face/vertex samples, explicit per-island vertex pagination. Includes mesh eyelashes/cards and loose vertices; no fabricated semantic names.
- mesh.texture_corners: simple direct UV mapping to image texel, refuses indirect shader vector graphs; texture pixel buffer is not shaded output.
- material.socket_state, material.image_state, mesh.shape_state: fingerprints for scoped safe edits. Image buffer packed/generated may be hydrated locally, unloaded external image files are not opened implicitly.
- Additional explicit repair kinds: strand (uniform translation of selected strands, other points unchanged), component (one selected connected mesh island), material_socket (unlinked numeric default, single-user material), image_pixels (single-user generated or packed float buffer, no saving), shape_key (local non-Basis relative key, other keys unchanged). All require previous observed signatures, exact prior values, explicit numeric bounds and verified postcondition; no general arbitrary-code interface. Artist intent remains necessary to choose the desired target and threshold.
- blender.perception.compare_pair: official Blender same-snapshot surfaces processed locally by Rust BVH, capped face IDs and clearance, pre-contact points approximate, no containment claim.
- blender.perception.session_trace_modifiers: explicit disposable-child-only modifier prefix evaluation, originally disabled modifiers remain disabled; restores all viewport flags and last observed geometry.
- blender.perception.session_deformation: explicit disposable-child-only localized edge length and polygon area ratios between evaluated frames; same ordered topology mandatory; intentional stretch may be valid. Restores original frame.
- blender.perception.live_connect / live_capture / live_repair / live_disconnect: token-authenticated local add-on, read-only by default, both modes tested through actual Blender background with its main-thread callback pumped. Live GUI timer not directly tested; package not installed in owner's Blender. No saves or arbitrary execution.
- Current candidate installable package `target/mistral_supervisor/aether_live_perception_1_0_6.zip`, SHA256 `b539319bebb5154a9f8c1812d572942806820c4d4467dabfe62c22744523fa26`, extension manifest validated by official Blender. Prior v1.0.4 packaged strand repair tested on real Blender. Keep older builds; do not install automatically.

Proofs: official synthetic material socket roughness .3→.45 and exact restore; one component (vertices3/4/5 only) moved .2 world units; modifier trace6→54→54; generated float pixel [1,0] changed and restored, MCP packed float source image edit passed STDIO/HTTP after safely hydrating embedded image; relative shape key index0 only and other keys unchanged, MCP STDIO/HTTP passed. Deformation triangle actual3 issues including edge/face stretching ratio2, restore original frame. These are measured correctness tests, not artistic AAA validation or universal Blender operation coverage.

## 1.0.7 particle additions
- particles.summary: actual evaluated emitter state counts, live-particle world positions/bounds, speed min/max/mean, optional explicit maximum-speed threshold and localized particle IDs; 5/5 actual test particles identified above threshold.
- particles.settings_state: selected source legacy EMITTER properties and fingerprint, deliberately separate from actual cached evaluated particle state.
- repair kind particle_settings: explicit local unique unanimated source emitter property change, typed allowlist, RNA bounds, old value/fingerprint, displacement/value delta cap, other tracked settings unchanged, no save. Actual count 5→8 then exact source restore passed. This does not claim simulation caches updated or visual quality guaranteed; capture evaluated frames after change.
- Current package candidate 1.0.7 SHA256 `17d3fef5536fedf8c4f3269154f1a49835cc3b6b0f42a25c9797b99625b8c408` official extension manifest validation passed. Keep 1.0.6 as prior tested package.


## 1.0.8 structured visual review and localized QA (26 Dec 2026)
- `perception.methods` (inner request) and `blender.perception.methods` (native MCP, no Blender launch): discover the current 36 method schemas, accepted parameters, defaults and descriptions. Use the actual method schema before requesting an unfamiliar audit.
- `scene.bounds` / `scene.nearby`: paginated evaluated bounds and AABB gap lower-bound candidates, not an actual collision test. Use `compare_pair` for surface intersection/clearance.
- `mesh.material_audit`: face slot assignment, connected upstream image nodes, declared UV layers and missing resources. Does not implicitly load external images. Unconnected image nodes are not assigned defects.
- `mesh.topology_report`, `mesh.qa`: localized edge/face trouble, boundary policy open/closed/hair/generic, issue IDs and bounded pagination. Profiles make assumptions explicit; an intentionally open surface is not inherently faulty.
- `mesh.edge_profile`: geometric dihedral angles and corresponding edge/face IDs, normals, seam and material context; not shader or normal-map output.
- `camera.visibility_grid`: sampled geometric first hit, object table, background fraction and cell labels; approximation, not a rendered pixel mask.
- `blender.perception.render_review`: disposable official Blender camera and optional studio light rig, actual PNG as MCP image content plus structured camera, world-to-pixel projection, visibility grid, image SHA256, scope and artifact path. Accepts explicit project-relative `.blend`, exact object name, 64–1024 pixels per axis, 1–64 samples, predefined views, optional region center and extent. Uses original scene geometry/materials but a review camera and optionally additional lights; not a claim about original composition or artist intent. No source save, arbitrary script, or cross-workspace path. Use scene camera capture for actual original camera analysis. Current render output root is `target/aether_perception_reviews` and each review is preserved locally for audit.
- Actual official Blender 5.2.2, both Rust MCP STDIO and HTTP: a 160×120 rendered cube, PNG decoded from typed image matches local bytes and per-render SHA256, known world point projects to (80,60), 16 of 64 geometric sample cells hit the cube, remainder background; traversal and 1025px requests rejected, input SHA unchanged. Two renders may differ in bytes; each is independently verified. Headless package QA validated with actual official Blender callback; no user GUI install yet.
- Current package `target/mistral_supervisor/aether_live_perception_1_0_8.zip` SHA256 `e47674bc31fa05557bc945da122b67611bd3cd12f0e8039c97b08d7cae40fd35`. Previous full native workspace 650 passed/0 failed before the Rust image-output addition; targeted new regression recorded separately. The official engine provides Blender functionality, but AETHER does not expose every operation as a verified agent API.


### 1.0.8 native visual review revision: actual rendered target mask
Set `spec.target_mask=true` with the Cycles review engine. The disposable worker assigns pass index 1 to the requested object and zero to all other source objects, creates a new compositor whose only outputs are its beauty image and binary ID mask, and renders both. The result has a second typed MCP PNG (beauty first, mask second), SHA256, exact count/fraction of selected-object pixels, inclusive bounding box in top-left coordinates, rendered-pixel membership for each requested world point, and the layer's alpha threshold. This is the actual Object Index pass with anti-aliasing off, not a fractional opacity/alpha matte, semantic face label or exact material segmentation. Linked immutable objects that cannot be assigned a unique index fail closed. Selected source instances may share membership. The original source is not saved and its original compositor output nodes are not executed. With target_mask=false the original one-image review is retained.
Synthetic actual Cycles visibility experiment: target cube fills 5,184 pixels (27% of a 160×120 image) before occlusion; after a foreground blocker it fills 3,888 pixels (20.25%), precisely 1,296 fewer. Same outer bbox, central projected point loses selected-object membership and is geometrically occluded; an unblocked edge point stays visible, an outside point has no pixel. This verifies the actual render pass rather than estimating from a sparse geometric grid.


### Explicit durable repair checkpoint (native revision)
`blender.perception.session_export_copy` requires the matching repair-enabled disposable session ID and `confirm_copy:true`; no caller path, no overwrite. New compressed scene copy under `target/aether_perception_exports`, returned via `blend_relative`, SHA256 and byte count. Original source SHA checked before and after the operation; Blender working file path must stay unchanged. Relative asset paths remapped by official Blender; external assets/caches are still dependencies, not automatically embedded. Dirty image buffers refuse export explicitly to prevent silent loss. Read-only and stale-session export rejected. Closing a session does not save the source. Never expose a copied scene outside the local workspace without separate authorization.
Verified actual official Blender 5.2.2 through STDIO/HTTP: new vertex coordinate persisted through reopen, all seven other vertices unchanged, ordered topology unchanged, copy SHA matches bytes, source SHA unchanged, distinct successive checkpoint paths. At fixed camera/extent, real Cycles target mask changes from 5,184 to 5,602 pixels after the deliberate vertex movement; this is a measured edit, not an automatic aesthetic correction. An external 4×4 image fixture resolves to exactly the same external file after remap, no dirty image export, no destination overwrite.


### Lossless explicit float image checkpoint
In repair-enabled **disposable** session only, `session_repair` kind `image_pack` accepts exact object selector, slot, node name, expected `material.image_state` signature, and `confirm_pack:true`. Refuses non-local/shared/unsupported/nonfloat/clean image, stale signature, nonfinite data or missing confirmation. Packs only the selected dirty generated or already-packed float image into its datablock; verifies exact full float buffer and color metadata signature before/after, packed bytes, clean flag and same session UID. A failed postcondition quarantines the disposable session against subsequent export or repair; no universal rollback claim. Not a live GUI pack operation. Reopen exported copy and confirm the same image signature; the operation never writes a separate external texture or the source scene.
Actual official Blender 5.2.2 tests: generated float buffer (including negative and >1 values) survives pack/reopen exactly; existing packed Non-Color float buffer preserves exact data after repack/reopen. Actual Rust MCP STDIO & HTTP: edit one of four pixels, dirty copy export rejected, stale pack signature and missing explicit confirmation rejected, then pack, copy export and one-shot reopen verify exact whole-image signature, all four measured pixel values and unchanged source SHA. The image pack endpoint is not exposed by the live bridge.

### Actual rendered surface samples
For Cycles review with `target_mask:true`, set `surface_pixels:[[80,60],...]` (1–128 integer pixel pairs within frame, top-left origin). Result `surface_samples` contains the target-gated 32-bit OpenEXR pass values: `position_world`, `depth_world`, `shading_normal_world`, `uv_render`, `diffuse_color_linear`, `glossy_color_linear`. Non-target pixel values are deliberately null. Temporary EXRs are used only locally, then removed; report retains pass SHA and color-space metadata, plus actual PNG beauty and object mask as before. Not source-face identity or exact material assignment; passes may differ in edge antialiasing and sampling; diffuse/glossy colors are Cycles components, not raw shader socket values. UV is active render UV.
Real official Blender known cube test: central depth 5, y=-1 position, normal approximately (0,-1,0), valid UV, background sample null. Separate planar shader experiment introduces procedural Bump without moving geometry: sampled world positions remain on plane, shading-normal vector deltas 0.1494, 0.2420, 0.1507 at three fixed render pixels. Thus the agent can numerically distinguish real shading relief from geometry. No claim that these samples alone measure artistic quality.


Each qualifying rendered position now also gets `nearest_mesh_face_candidate` when the selected evaluated mesh fits the BVH budget. It includes scoped evaluated face ID, nearest position/distance, threshold, candidate face vertex indices and material slot/name, geometric normal, and measured angle to Cycles shading normal. It is a nearest-surface association, not a render face ID. Source candidate index is only supplied on a near hit with no modifiers and matched ordered source/evaluated polygons. Render-time displacement, render-only modifiers, instance transforms and coincident surfaces can invalidate correspondence; distance and provenance remain explicit. Over-budget or non-mesh targets report unavailable rather than guessing. Cube front pixel (80,60) maps to candidate face 3, vertices [4,5,1,0], distance 8.43e-8 world units. Planar bump changes shading-to-geometric angle from 0 to approximately 8.57 degrees at center with position unchanged; simple subdivision correctly withholds source-face candidate.


### Rendered hair/eyelash association
For a CURVES target, surface samples additionally include `nearest_curve_segment_candidate`: evaluated curve index, scoped curve and endpoint IDs, nearest control-polyline segment, interpolation t, world centerline and distance, interpolated local radius, world radius only for uniform orthogonal transform, second-nearest distinct strand distance and ambiguity flag. Source candidate is withheld if any modifiers, mismatched source/evaluated point ranges, near tie, nonuniform scaling or distance beyond radius+tolerance. Explicit budget 100k points, 50k curves and ≤1M sample×point comparisons. This is a geometric candidate from a rendered position, not strand-ID pass; actual spline interpolation, radius, overlap and instances may differ. Mesh hair cards use mesh candidate instead.
Real official Blender Cycles fixture: two separated 3-point strands, binary target mask 840 pixels; pixel (62,60) maps to candidate strand 0, global points [0,1], centerline distance ~0.01126; (98,60) maps to strand 1, [3,4], distance ~0.00526; center background null. Coincident strands explicitly ambiguous with no source candidate; nonuniform scale withholds world radius and source candidate. Both actual MCP transports validated.

End-to-end actual MCP STDIO/HTTP proof: pick strand 1 from rendered pixel (98,60), inspect source curve page/fingerprint, translate only its three control points using bounded strand repair, export copy and reopen, re-render fixed camera. Pixel (98,60) changes from target to background, new pixel (86,60) maps to strand 1, pixel (62,60) remains strand 0; first strand unchanged, selected strand length conserved, reopened position signature and copy/source SHA verified. This is a deliberately controlled synthetic hair repair workflow, not an artistic eyelashes deliverable.


### Typed shader input AOV probes (native revision)
With `target_mask:true` and `surface_pixels`, `render_review` accepts `shader_probes` containing 1–8 exact selectors `{"slot":0,"node_name":"Principled BSDF","input_identifier":"Roughness"}`. Only local material trees, enabled top-level VALUE/RGBA inputs and a single supported scalar/color link (or unlinked numeric default) are accepted. In the disposable Blender worker, a unique output AOV copies the chosen upstream connection or default; the original save is never modified. The Material Index pass gates the AOV value by requested material as well as binary object mask. `shader_probe_values` align with `surface_samples.shader_probes.probes`; a nonmatching material or background returns null. AOV can evaluate a branch even if it is unused in the final compiled BSDF, so this is not proof of final contribution; sampling/antialiasing can differ across passes, RGB omits alpha. Material probe IDs are review-local, 0 means unrequested material. Temporary 32-bit files removed after sample; SHA/color-space evidence retained.
Real official Blender 5.2.2 two-material fixture: procedural roughness sampled at two left pixels = 0.6168161 and 0.4880828; metallic 0.3000000, base-color RGB ~[0.2,0.4,0.6]; left probes null on right, right roughness 0.75 only on right, all null on background. Actual Rust MCP STDIO and HTTP then capture right material socket state, bounded edit 0.75→0.40, explicitly save new copy, reopen and render again. Right pixel AOV 0.40, left samples unchanged exactly, other tracked socket state unchanged, original source SHA unchanged. Four invalid selectors/options rejected. This validates measured shader values and controlled persistence, not universal procedural graph equivalence or aesthetic quality.


### Local launch and isolated extension installation
`tools/start_aether_mcp.ps1` provides STDIO or loopback HTTP; actual PowerShell launcher handshake from outside the AETHER working directory passed. `docs/AETHER_MCP_LAUNCH.json` contains a local launch descriptor and `docs/AETHER_DEMARRAGE_FR.md` explains use. The official Blender extension CLI installed and enabled the 1.0.8 package into an isolated workspace-only Blender profile (separate USER_RESOURCES/CONFIG/EXTENSIONS/SCRIPTS). Restarted official Blender background process confirmed enabled module loaded from the isolated profile, actual AETHER read-only start/stop operators, timer registered/unregistered, actual localhost authentication and QA capture with manual main-thread callback pump; wrong token rejected. This is installation/restart proof, not an automatic GUI timer test or activation in the user's normal Blender profile. No actual user scene or installed official program was changed.
