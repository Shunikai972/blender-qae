# AETHER — audit global des travaux restants

Instantané en lecture seule : 2026-12-25T01:45:32.361965+00:00. Référence Blender 5.2.2 LTS d13f752e3b9c. Les fichiers de suivi Gemini ne sont pas modifiés.

## Ce que signifient les chiffres

- Cartographie historique : 160 critères PARITY_VERIFIED sur 200 et 40 TESTED. Ce n’est pas 80 % de Blender. Les 34 sous-systèmes sont tous PARTIALLY_PORTED_VERIFIED ; 6 autres critères TESTED décrivent des contrats propres à AETHER.
- 27 crates, 2 499 identifiants opérateurs, 564 classes de nœuds, 83 modificateurs et 4 012 structs / 76 856 propriétés RNA. Inventaire ou déclaration ≠ validation exhaustive.
- R2 statique : 2 200 opérateurs déclarés implémentés, 239 refus explicites, 60 non routés. La validation live R2 est confirmée : 2 499/2 499 identifiants, refus brush.asset_revert vérifié ; 9 opérateurs avec preuve différentielle partielle, 2 190 autres déclarés implémentés non vérifiés indépendamment par ce lot et une approximation.
- Les 90 classes Geometry Nodes du lot ciblé sont un sous-ensemble des 266 classes GEOMETRY du registre : 13 partiellement vérifiées, 77 non testées, 0 complètes.
- La documentation principale s’arrête à W166, alors que le projet local contient W179. W179 indique 612,20 ms/image à 768×432 (~1,63 FPS), 24/24 tests render lib ; il reste cinq readbacks du G-buffer et ~21 Mo d’uploads. Ce lot de rendu est documenté par Gemini, non rejoué par cet audit.
- Le premier commit public du lot Codex est `dea4d26`. Le rendu local évolue en parallèle ; ne pas supposer que le dépôt contient chaque changement ultérieur.

## Priorités pratiques

### 1. Scene / depsgraph / RNA
Full COW multi-threaded dependency evaluation, recursive instance and cross-object data lifetimes, animation/constraint evaluation, runtime RNA callback hooks and complete BKE kernels (Metaball/Lattice/Speaker/MovieClip).

**Evidence:** subsystem.blenkernel, depsgraph, makesrna; API is dirty/tag/topological order in aether_depsgraph.

### 2. Operator semantics / modal tools / UI
239 explicit refusal and 60 unrouted at R2 static checkpoint; verify declared native routes by real mutations and context/undo; implement modal selections, mesh edit, drag/import, OS features only where relevant. Native multi-window editor shell, viewport tools and add-on API remain incomplete.

**Evidence:** wave84_operator_audit.json R2 static; codex_operator_audit R1 actual 2499 inventory; R2 live audit pending in integrated validation.

### 3. Nodes / modifiers / geometry
Field and typed attribute propagation across all domains, n-gons, custom normals, graph import and nested zones, partial realization, arbitrary boolean and mesh editing; 13/90 target GN classes PARTIAL, 77 UNTESTED; broader 266 geometry node entries. Modifier chains/cage editing, texture/shader/compositor nodes need actual independent tests. Native quad remesh still 6 of 12 PARTIAL; budget/quality gaps.

**Evidence:** codex_geometry_nodes_inventory.json; node_behavior_matrix.json categories; quad R3 archived evidence.

### 4. Rendering / viewport
Improve G-buffer rasterization and remove GPU→CPU readbacks, real-time large scenes, full scene image and temporal validation against EEVEE/Cycles, partial-alpha shadows, full SVM/OSL and effects/material interactions. Recent independent Wave 170, 169, 178, 179 cover parts once listed missing, not full parity.

**Evidence:** W169 3/3 MIS fixtures, W170 GPU fog/temporal, W178 32/32 Principled sockets wired, W179 24/24 render lib tests and 612.20ms warm 768×432, 5 G-buffer readbacks and 21MB uploads remain; Gemini evidence read-only, not replayed by this audit.

### 5. Interchange / asset IO / rigging
Full arbitrary FBX bind orientation, layer mixing and cubic/weighted tangents, smooth normal fans; complete USD composition and constraints, glTF sparse/multi-UV/KHR, legacy .blend and library override roundtrips, robust arbitrary data versioning; OpenVDB Blosc2/v3 and nonaffine, HalfFloat writing, Alembic broad properties. EXR broader writer/read formats, Freestyle viewmap and MTL/vertex color roundtrips.

**Evidence:** io_capabilities.json W166 baseline + Codex IO reports, later lanes corrected many fixtures.

### 6. Simulation / physics / sculpt / animation
Full FLIP/Mantaflow, complex cloth/rigid collisions and caching, broad particles; iTaSC IK, action layers/NLA and drivers; interactive sculpt/Dyntopo/multires, arbitrary brush topology and performance.

**Evidence:** subsystem.simulation, animrig, ikplugin, sculpt and source public APIs.

### 7. Compositor / Grease Pencil / Freestyle
Real-time arbitrary compositor scheduler, GP full effects stack, full Freestyle visibility/view-map and style modules.

**Evidence:** subsystem.compositor, shader_fx, freestyle; aether_compositor finite node operations and DAG.

### 8. VSE / audio / add-ons / UI infrastructure
FFmpeg video decode/encode and timeline effects, audio device/playback/advanced mix, waveforms, production editor, native desktop UI/tool modes, full font shaping/i18n, asset gallery; optional sandboxed Python runtime/add-ons if required.

**Evidence:** aether_audio and aether_sequencer ~88 handwritten Rust lines each; basic buffer/WAV/RMS/timeline API. aether_python safe parser only; subsystem.windowmanager, blenfont, blentranslation, asset_system.

### 9. Verification / release
Independent coverage ledger per behavior and real reference fixture; clean full-workspace/all-feature build after Gemini freezes, CI and reproducible platform packages, complete scene workflows, longer random/property/fuzz/load tests, resource usage and fail-closed paths.

**Evidence:** Historical W166 193/208 tests not current full-workspace replay; current scoped suite 181/181, no claim whole app 100%.

## Les 34 sous-systèmes : lacunes déclarées dans la cartographie historique

Elles ne sont pas des 34 nouveaux échecs ; des cas ciblés peuvent avoir été corrigés depuis cette cartographie.

| Sous-système | Lacune historique (à revalider avec les travaux récents) |
|---|---|
| subsystem.CMakeLists.txt | Clang AST analysis and upstream test suite |
| subsystem.animrig | Full action layers blending, arbitrary python drivers disabled by default |
| subsystem.asset_system | Preview thumbnail gallery UI |
| subsystem.blendthumb | PNG-compressed preview encoding inside .blend save |
| subsystem.blenfont | Full FreeType/OpenType glyph shaping & kerning |
| subsystem.blenkernel | Full Metaball/Lattice/Speaker/MovieClip kernels |
| subsystem.blenlib | BLI full container/task-pool surface |
| subsystem.blenloader | Library override roundtrip |
| subsystem.blenloader_core | Older pre-5.0 legacy version patching |
| subsystem.blentranslation | Runtime plural-form expressions & full UI string binding |
| subsystem.bmesh | Exact arbitrary non-manifold boolean edge cases |
| subsystem.compositor | Full multi-pass realtime compositor graph scheduler |
| subsystem.cpucheck | AVX-512 runtime dispatch kernels |
| subsystem.datatoc | Icons/fonts embedded bundles |
| subsystem.depsgraph | Full COW multi-threaded frame evaluation graph |
| subsystem.draw | Full EEVEE Next screen-space GI & probe cache |
| subsystem.editors | 975 refused routes and 257 unrouted operators |
| subsystem.freestyle | Full Python style-module viewmap chaining |
| subsystem.functions | JIT/multi-function SIMD batch evaluation |
| subsystem.geometry | Full curves/hair/volume attribute domain transfer |
| subsystem.gpu | Bindless descriptors & GPU-driven indirect culling |
| subsystem.ikplugin | Full iTaSC solver |
| subsystem.imbuf | AVIF/JPEG2000/WEBP/DPX |
| subsystem.io | Full custom dict USD & multi-prim animation import |
| subsystem.makesdna | Automated C-header struct regen |
| subsystem.makesrna | Full runtime RNA callback hooks |
| subsystem.modifiers | Deep multi-modifier interactive cage editing |
| subsystem.nodes | Full numerical shader equivalence across all BSDF/volume variants |
| subsystem.python | Sandboxed optional scripting runtime |
| subsystem.render | Full Cycles MIS/SVM/OSL/spectral parity |
| subsystem.sequencer | Full FFmpeg video encode/decode & waveforms |
| subsystem.shader_fx | Full realtime viewport GPencil FX stack |
| subsystem.simulation | Full FLIP/Mantaflow solver parity |
| subsystem.windowmanager | Native multi-window OS desktop shell |

## Périmètres récents

- Codex : champs et zones, geometry nodes, Alembic/OpenVDB, FBX/USD, quad et MCP. Voir les six rapports par lot et `mapping/codex_swarm_6_summary.json`.
- Gemini : rendu avancé W167–W179 ; les cases anciennement uniquement listées comme manquantes (MIS, volumétrie, débruitage, sockets Principled) sont maintenant au moins partiellement exercées. La prochaine cible est le débit interactif et la vraie validation sur scènes longues/complexes.
- L’objectif AETHER AI-first n’exige pas forcément l’imitation de tous les menus de Blender. Prioriser un moteur de données robuste, des opérateurs vérifiables et des workflows complets avant la reproduction de chaque action UI.

Inventaire machine détaillé : `mapping/codex_global_remaining_audit.json`.

Revalidation du lot Codex terminée : 181 tests Rust passés, neuf bancs différentiels et audit opérateurs RC0. Les six comparaisons quad partielles restent explicitement partielles.
