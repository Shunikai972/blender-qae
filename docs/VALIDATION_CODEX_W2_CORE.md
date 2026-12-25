# AETHER Codex W2 - data engine (A2)

Reference: Blender 5.2.2 LTS `d13f752e3b9c4f8c261cda552b1021f8bcc0382c`. Scope: `aether_core`, `aether_depsgraph`, `aether_scene`, `aether_rna`, `aether_python`, `aether_semantics`, math only if necessary. No modifications to DNA, nodes, render, MCP or Gemini files. Native Rust only, `forbid(unsafe_code)`. Blender Python only as an explicit reference harness.

## Tranche 1: evaluated graph, actual frame data

- Stable ID keys, validated DAG, deterministic levels, parallel bounded workers, dirty descendant invalidation, immutable Arc snapshots, failed frame cannot publish partial results, removed data snapshots may be retained by prior clients.
- `FrameRuntime`, `FrameOptions` explicit parent inverse, linear keyed object transform, world Copy Location constraint, source/modified/world mesh COW, shared MeshId consistency, nested collection instances with offsets, cycle/missing dependency checks. No change to legacy SceneObject world-eval signature. Explicit integration by MCP per A6.
- Verified native example `codex_w2_frame`: **51/51 real Blender cases over 795 values**, max absolute residual `1.22135e-6`, fixed tolerances `2e-5 + 5e-6 * abs(reference)`. Includes six frame evaluations (fractional and reverse/repeat), parent-chain with nonuniform scale, nonidentity inverse, Copy Location invert/mask/offset/influence, Array modifier, nested collection instance and shared mesh mutation. Native invariants verify clean branches kept Arc identity, failed cycle and recursive instance frame preserved previous scene snapshot, deletion did not kill a client-held snapshot. These are native tests, not numerical claims about Blender's internal task scheduler.
- `Scene` stable-ID transaction diff now detects same-size vertex/face/attribute edits, same-count modifier changes, renames, parent/material/collection changes, scene frame and semantics. Add checked parenting, source data duplication, shared edits, single-user split, checked deletion, immutable selector pruning, finite transform validation. Tests of these new methods prepared separately, not yet linked at this checkpoint.

## Tranche 2: RNA, restricted script runtime, i18n and data kernels

- `RnaRuntime<T>` explicit getter/setter/update bindings, typed value validation, inherited metadata, readonly gating, numeric clamp to Blender hard limits and binary32; staged batch mutation with update events. A6 integrating concrete MCP bindings; generic callback test alone is not full object RNA equivalence.
- `BpyRuntime<T>` strict compiled callback registry, explicit capability allowlist, default disabled. Script and typed plan limits, full preauthorization, atomic edit rollback; no CPython, system commands or arbitrary code. Host callback must not perform external side effects. User request for refused features does not enable arbitrary script/shell execution.
- Gettext `.mo`: retain metadata and plural translations, validate header/version/terminators, parse bounded C-style plural expressions with short-circuit and overflow checks. Locale 10-catalog reference prepared; real Blender catalog files have header expressions but no plural entries for examined languages, so mark message-form selection separately from catalog lookup.
- Lattice tensor-product BKE deformation: four interpolation bases, U-fastest grid, arbitrary affine target/lattice transform, boundary clamp, singleton axis, modifier and control-point weighting. Blender 8-case oracle prepared and actually generated; native example not yet linked at this checkpoint.
- CDF parser strict or per-row diagnostics with version/UUID/path normalization (matches source), optional simple name, UUID-preserving subtree moves/removes. Duplicate-path preference and reload semantics remain partial until tested against upstream tests.

## Reproduction

PowerShell, A2 designated target, maximum two jobs and linker coordination.

`cargo test --offline --target-dir target/codex_w2_core -p aether_core -p aether_python -p aether_rna -p aether_depsgraph -p aether_scene -p aether_semantics --lib -- --nocapture` : 22 passed, 0 failed on tranche 1/2 source.

`cargo build --offline --target-dir target/codex_w2_core -p aether_scene --example codex_w2_frame`

`python tests/differential/verify_codex_w2_core.py --built` : 51/51.

`mapping/codex_w2_core_frame_report.json` records actual numeric expected/native outputs and all cases. `mapping/codex_w2_core_ledger.json` records the enumerated lane behavior gaps. Do not equate any of these scoped proofs with complete Blender parity.

## Open tasks at this checkpoint

- Link and exercise new lattice, locale, CDF and datablock tests.
- Concrete RNA scene/MCP integration via A6 and independent entrypoint replay.
- BKE metaball density + reference surface quality (work staged, not yet compiled), Speaker/MovieClip metadata (work staged, no playback/decoder), atomic hierarchy-aware spatial semantics, broader asset CDF service and preview gallery.
- Full Blender dependency graph operations, animated constraint/rig/action integration with A5, nested arbitrary scene/instances, clip decoding/tracking, full RNA hooks, sandboxed add-on execution (not arbitrary by default), font shaping/UI context remain unproven.

## Tranche 3 / R2 checkpoint — validated and failed cases retained

- **29/29 Rust tests**: 23 unit tests + 6 dedicated integration tests covering same-count mesh/modifier changes, stable IDs/shared source lifetimes, failed transaction rollback/undo/redo, actual upstream CDF fixture, duplicate-path first-loaded catalog service, parent-aware clearance, scene persistence atomic replace and bounded checked load. Source compatibility wrapper `AssetCatalogService` avoids changing `AssetCatalog` public struct literals.
- Frame graph replay: **51/51**, 795 values, 1.22135e-6 max absolute.
- Lattice: **8/8** real Blender cases, 216 scalar coordinate comparisons; maximum absolute 6.8154000066e-7, fixed 3e-6 tolerance. Four interpolation types, mixed, inverse weights, control point weights, singleton grid axis. See `mapping/codex_w2_core_lattice_report.json`.
- Speaker metadata: **24/24** actual Blender RNA defaults and clamp assignments. Native explicit sound-reference registry and clip frame/source mapping assertions passed; no actual playback, decoded source verification, MovieClip tracking or proxy/render validation. See `mapping/codex_w2_core_media_report.json`.
- GNU gettext: **44/44 exact groups**, 715 values (11 x 65), ten .mo catalogs installed by Blender and one synthetic plural/context fixture. Oracle Python GNUTranslations over actual catalog files, not a Blender GUI translation run. See `mapping/codex_w2_core_locale_report.json`.
- RNA concrete A6 bindings: **5/5 exact** actual MCP `rna.bound_get`/`rna.bound_set_batch` vs Blender, Object transforms and binary32, Bevel width/segments, frame integer/subframe; reported under A6 only `mapping/codex_w2_rna_mcp_parity_report.json`. No claim execution of all 76,856 RNA properties.
- Metaball R2 **3/6 quality**, failures explicitly retained `mapping/codex_w2_core_metaball_report_R2_diagnostics.json`: Cube rejected by grid budget, ellipsoid/family native field residual >0.006 despite manifold and good volume/bounds. Native/Blender topology deliberately not identical. R3 patch prepared with mathematically conservative tighter positive-element bound, unchanged spacing/budget, actual edge-root bisection. Do not mark as passing before replay.
- The 23 lib tests include bounded multiline parser/comments/quoted literals, capability-gated compiled native script runtime and rollback. Default disabled; no arbitrary Python/OS/network. Additional callback panic recovery tests staged for next link.

Reproduce the additional examples and benches with designated target:

`cargo test --offline --target-dir target/codex_w2_core -p aether_scene --test codex_w2_datablocks`

`cargo build --offline --target-dir target/codex_w2_core -p aether_scene --example codex_w2_frame --example codex_w2_lattice --example codex_w2_metaball --example codex_w2_media -p aether_core --example codex_w2_locale`

`python tests/differential/verify_codex_w2_core_lattice.py`

`python tests/differential/verify_codex_w2_core_media.py`

`python tests/differential/verify_codex_w2_core_locale.py`

`python tests/differential/verify_codex_w2_core_metaball.py` (R2 red, next run after R3 link).

## R3 — corrected metaball extraction and callback atomicity

- `cargo test --locked ... --lib` and dedicated scene integration: **32/32 Rust tests**, 25+7. New tests cover absent/negative metaball fields, invalid radius and bounded grid rejection, and injected panic rollback for native RNA and restricted script callbacks. No arbitrary Python activation.
- R3 real Blender surface quality replay: **6/6 main + 2/2 independent holdouts** with the same acceptance thresholds as red R2. All eight native surfaces watertight, maximum native implicit-field residual 4.3819215e-5 (limit 0.006), maximum absolute axis bound error 0.005210235 (limit 0.03), maximum relative volume error 0.01630638 (limit 0.04). Reference Blender vertex field residual max 0.001420497. Analytic positive-contributor threshold/N bound solved the Cube grid budget without increasing max grid size or changing sampling spacing; 12-step bracketed true field edge roots solved residuals. Native tetrahedral mesh topology intentionally different from Blender BKE polygonizer.
- Evidence: `mapping/codex_w2_core_metaball_report.json`, `mapping/codex_w2_core_metaball_holdout_report.json`; prior R2 main and holdout diagnostic reports retained, not overwritten. New holdouts include distinct object family members with arbitrary nonuniform transforms and mixed positive Capsule+Plane/negative Ball.
- Remaining data-graph work: additive `FrameDemand` for explicit matrix-only/selected local/world mesh and cached BVH (staged, not linked); A6 frame-entrypoint schema agreed. Additive asset tag/type metadata filter and gallery tree index (staged, actual bpy metadata oracle prepared). Existing scene join legacy defects now separately tracked; actual Blender linked active join changes shared source data for unselected survivors. Full scene join correction and broader shape-key/domain data are still incomplete.

## R4 — selective evaluated data and asset index

- 8/8 dedicated scene integration tests, including matrix-only/selected local/world mesh demand and cached BVH against actual parent and Copy Location relationships, request schema/default validation, Arc reuse/invalidation, query raycast, and shared-source conflict atomicity. Old all-object `FrameRuntime::evaluate` remains API-compatible. Blender frame replay still **51/51**, same tolerance/result.
- Native cold debug microbenchmark (`mapping/codex_w2_core_demand_report.json`): 64 objects, 65,536 vertices, 61,504 faces, 2 workers, three fresh graph evaluations per variant. All data: 256 nodes and median 567.0303 ms; matrix-only: 64 nodes, median 7.4634 ms, exact equal output matrices, no unrequested world meshes. Ratio **75.97x** for this same-native targeted-demand workload, not a Blender speed comparison or a general performance claim.
- Native AssetFilter/gallery metadata model: 6/6 exact queries over 5 real bpy-marked asset metadata records, type/all-tags predicate in pinned `ED_asset_filter.cc`, additional Unicode query/catalog ancestor and unassigned index behavior. No UI, thumbnail generation or file scan claimed. `mapping/codex_w2_core_assets_report.json`.
- A6 actual `scene.evaluate_frame` tool independently compared 4/4 (3 exact, 1 numerical max 3.814697269e-7). Request-local cache, no claim persistent MCP COW. `mapping/codex_w2_frame_mcp_parity_report.json` belongs to A6, not double counted.

## R5 — raw object join and transform apply

- 12/12 scene integration tests linked and executed, including R4 cache tests, atomic data lifetime operations, join NULL name-only/ID-backed refusal, malformed shape keys, incompatible attribute type/domain, surviving dangling child rejection, exact child TRS keep-world and shear rejection, shared-source apply refusal/make-single-user, Empty allowed and unsupported nonmesh data rejected. Earlier 25 R3 library tests remain valid for that earlier source snapshot; broad replay on R6 needed.
- Actual Blender object join raw fixture: **239/239** scalar checks; base-relative shape-key variant **335/335**; name-only NULL active **240/240**. Source modifiers are not applied, active Array retained (raw 10 / evaluated 20 vertices), surviving linked object stays same source mesh (10 vertices); loose edges, typed same-schema POINT/EDGE/FACE/CORNER attributes, UV/point-color defaults, vertex groups/order correspondence, slot dedup, local parent matrices. Source-only shape key offsets transformed linearly and active same-name key value wins; new source keys preserve value/order. Absolute and non-Basis relative keys are not represented in current IR.
- Name-only NULL other: **238/239** scalar checks. One genuine red face material index mismatch; `mapping/codex_w2_core_join_null_other_report_R5_diagnostics.json` preserved. Pinned BKE `editors/mesh/mesh_join.cc`: absent FACE material_index layer remaps to first/null slot; actual explicitly stored invalid index on no-slot source is copied unaltered. Paired Blender probe: source all-zero index with absent attribute => mapped index 1; explicit assignment `material_index=0` creates layer => index 0 retained. AETHER Face always has a u32 and cannot distinguish absent vs explicit zero. R6 staged additive JoinOptions supplies actual source-presence IDs, no new sentinel or Mesh API break; original fixture captured real bpy attribute presence before join, expected values unchanged. Explicit ID-backed NULL remains unrepresentable, so fail atomically without inventing MaterialId(0).
- Actual `bpy.ops.object.transform_apply` with nonuniform rotated mesh, base-relative shape offset and child world transform: **61/61** scalar comparisons. Shared mesh default refusal confirmed in pinned Blender; use explicit make single user. Native child keep-world is supported when representable as exact local TRS; shear/singular cases require parent-inverse context, not fabricated matrix decomposition. Other data types (e.g. Camera/Light existing Blender cancellation) are not treated as mesh success. Legacy `object.visual_transform_apply` is separate operator behavior owned by A6, not claimed by this proof.
- Reproduce: `python tests/differential/verify_codex_w2_core_demand.py`, `verify_codex_w2_core_assets.py`, `verify_codex_w2_core_join.py` with optional `--shape-keys`, `--null-active`, `--null-other`, followed by `verify_codex_w2_core_apply_transform.py`. Joined fixture uses actual Blender-created materials, raw data, and scene objects; R5 NULL red remains until R6.

## R6 — full lane replay and explicit material_index layer presence

- Fresh --locked run: **39/39 native Rust tests** (25 library across six crates, 14 scene integration); all eight A2 examples rebuilt. **14/14 differential/benchmark scripts RC0** after source correction. No tolerance changed.
- Five actual Blender Join variants total **1292/1292 scalar checks**: raw239, base-relative shapes335, NULL-active240, NULL-other explicit239, NULL-other implicit239. R5 original 238/239 red report retained. Added `JoinOptions.material_index_present`; an actual explicitly stored FACE material_index layer is declared by selected ObjectId and applies to all selected users of same MeshId. Nonzero indices also imply presence. Legacy Mesh always stores Face index u32, so absent/all-zero remains a default assumption unless explicit context. The fixture now captures the real bpy attribute-layer existence before joining, and unchanged original expected result matches. The new holdout changes only whether the source stores the layer (implicit index0 -> remap null1 vs explicit index0 -> preserve0). BKE preserves explicitly invalid no-slot index5; native test also verifies no guessing of MaterialId(0) and unknown option context fails before mutation.
- Apply transform **61/61**, frame **51/51**, lattice **8/8**, speaker metadata **24/24**, GNU gettext **44/44**, asset metadata predicate **6/6**, metaball **6+2 quality** with prior bounds/residual unchanged. Native demand cold benchmark replay ratio69.5073x on same 64-object/65,536-vertex workload, 256 vs64 evaluated nodes; R4 archive 75.9748x retained, not Blender performance.
- Remaining explicit context: persistent built-in attribute-presence metadata requires a coordinated optional Mesh/IO schema (A1/A5/A3 confirmed no existing reliable channel); material NULL with actual ID-backed slots requires optional identity representation, deliberately not invented. Full attr promotion and absolute/relative-key chain semantics not claimed. A6 cross-lane scene frame and RNA MCP proofs remain independently counted, no fake cache persistence.
- Next approved atomic tranches: R7 lazy lookup index preserving original registry first-match/order, fresh native correctness/benchmark; then FrameDocument persistence, real cross-object lattice integration/dependency cache, pinned CDF reload overlays. Work remains ongoing beyond R6 verified scope.

## R7 - lazy exact registry indexing (native performance, not Blender speed)

- `aether_rna` retains all generated static metadata and API signatures. Lazy `OnceLock<HashMap>` indexes preserve pointer-identical first matches for every one of **4,012 structures and 76,856 property rows**, with declaration-order vectors for `properties_of`; unknown names, inheritance and prior numeric/readonly validation remain unchanged. No extra RNA callback is claimed.
- Fresh targeted `cargo test --locked --offline --target-dir target/codex_w2_core -p aether_rna --lib`: **5/5**. Includes one new entire-registry first-match/order assertion; overlaps the four previously validated RNA tests, so not 39+5 independent tests. R6 39/39 broad remains prior evidence. `cargo build ... -p aether_rna --example codex_w2_rna_index` RC0, followed by `python tests/differential/verify_codex_w2_core_rna_index.py` RC0 after releasing linker.
- Same-native **debug** lookup benchmark: 257 deterministic metadata queries repeated three times (771 total each trial), 3 trials against unchanged original linear predicate. Median linear 189.5356 ms, indexed 0.4064 ms (466.377x for this warmed direct-lookup workload). Cold initialization plus 257 indexed queries 67.1563 ms, measured separately. Native binary/source hashes in report/ledger. No Blender speed, full application speed, throughput or memory claim. `mapping/codex_w2_core_rna_index_report.json` records all trial values. Full RNA pointer/array/enum flags and callback coverage remain separate open tasks.
- R8 FrameDocument remains next scoped cycle; no source writes while shared linker owned by another lane.

## R8 - versioned FrameDocument and precise keep-world hierarchy

- Additive `aether.frame/0.1` `FrameDocument` owns existing Scene + explicit FrameOptions (parent inverses/tracks/constraints/instances). No legacy Scene JSON change. Full validation of scene and unused collection-instance definitions; matrix/instance graph evaluated before atomic sibling save and on bounded checked load. Reparent through real affine parent inverse and apply raw single-user mesh transform with exact child inverse compensation. Explicit keyed/constrained active apply reject and unparented shear/keyed bake requires separate context; no guessed projection. All source/option mutations staged, failed validation leaves previous document/file intact.
- Fresh integration `cargo test --locked --offline --target-dir target/codex_w2_core -p aether_scene --test codex_w2_datablocks`: **15/15** (14 prior cases +1 new combined FrameDocument test), and native `codex_w2_frame_document` example build RC0. Prior R6 broad and R7 targeted evidence independent; no summing repeated tests as new cases. New test covers exact child preservation with rotated nonuniform parent, reparent, keyed active rejection, unused collection recursion rejection, bounded load, persisted options equality and invalid-save rollback.
- `python tests/differential/verify_codex_w2_core_frame_document.py` RC0, real pinned Blender: **2/2 NUMERICAL_MATCH** shear-free reparent/apply, max matrix abs `1.6109538e-7`, **2/2 QUALITY_COMPARISON** pre-existing sheared child. Blender itself changes child's matrix by `0.4281997755` (reparent) and `0.4281997159` (transform apply). Native explicit exact-shear-preserving extension has world delta at most `4.4408921e-16` and reload delta `0`; those two are intentionally not Blender operator equality. Actual reference and native matrices, unchanged thresholds and source/example hashes recorded in `mapping/codex_w2_frame_document_report.json`. No full Scene persistence or animation bake claim.
- R9 cross-object Lattice remains future next token, R10 CDF reload overlays, R11 typed RNA and R12 Action/FrameRuntime proposed, no production changes during other lanes' linker lease.
