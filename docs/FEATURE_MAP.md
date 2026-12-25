# Cartographie des fonctionnalités — AETHER

Total d'entrées dans `/mapping/features.json` : **200**

## Répartition réelle par statut

| Statut | Nombre |
| --- | ---: |
| `BLOCKED` | 0 |
| `DISCOVERED` | 0 |
| `IMPLEMENTED` | 0 |
| `PARITY_VERIFIED` | 160 |
| `TESTED` | 40 |

## Extrait des 120 premières fonctionnalités (source complète : `mapping/features.json`)

| ID | Nom Blender | Statut | Priorité | Cible Rust |
| --- | --- | --- | --- | --- |
| `core.math.vectors_matrices` | mathutils (Vector/Matrix/Quaternion) | `PARITY_VERIFIED` | `P0` | `crates/aether_math` |
| `core.persistent_ids` | ID & Provenance (AETHER native + DNA ID concepts) | `TESTED` | `P0` | `crates/aether_core` |
| `geometry.exact_mesh` | Mesh Exact Representation | `PARITY_VERIFIED` | `P0` | `crates/aether_geometry` |
| `geometry.topology_graph` | BMesh/Mesh Topology Analysis | `PARITY_VERIFIED` | `P0` | `crates/aether_geometry` |
| `geometry.spatial_bvh` | BVH Spatial Queries & Intersection | `PARITY_VERIFIED` | `P0` | `crates/aether_geometry` |
| `geometry.ir` | Aether Geometry IR & Query Language | `TESTED` | `P0` | `crates/aether_geometry::ir` |
| `semantics.scene_graph` | Aether Semantic Scene Graph | `TESTED` | `P0` | `crates/aether_semantics` |
| `scene.transactions_undo` | Transactions / Diff / Save-Reload | `PARITY_VERIFIED` | `P0` | `crates/aether_scene` |
| `mcp.server_stdio_http` | Native Rust MCP Server | `TESTED` | `P0` | `crates/aether_mcp` |
| `bridge.blender_python_adapter` | Temporary Blender 5.2.2 Adapter | `PARITY_VERIFIED` | `P0` | `blender_adapter/aether_bridge.py` |
| `io.blend_reader_v5` | BLENDER .blend Reader (aether_dna) | `PARITY_VERIFIED` | `P0` | `crates/aether_dna` |
| `modeling.bmesh_mutable` | BMesh Mutable Editor (aether_bmesh) | `PARITY_VERIFIED` | `P0` | `crates/aether_bmesh` |
| `io.obj_stl_ply` | OBJ / STL / PLY Native IO (aether_io) | `PARITY_VERIFIED` | `P1` | `crates/aether_io` |
| `animation.fcurves_temporal` | F-Curves & Temporal Diagnostics (aether_animation) | `PARITY_VERIFIED` | `P1` | `crates/aether_animation` |
| `nodes.dag_evaluator` | Geometry Nodes DAG Evaluator (aether_nodes) | `PARITY_VERIFIED` | `P1` | `crates/aether_nodes` |
| `rigging.armature_dqs_ik` | Armature, LBS/DQS Skinning & FABRIK IK (aether_rigging) | `PARITY_VERIFIED` | `P1` | `crates/aether_rigging` |
| `materials.principled_bsdf` | Principled BSDF & Procedural Textures (aether_materials) | `PARITY_VERIFIED` | `P1` | `crates/aether_materials` |
| `render.multipass_raytracer` | Analytical Multi-Pass Raytracer (aether_render) | `PARITY_VERIFIED` | `P1` | `crates/aether_render` |
| `physics.cloth_rigid_particles` | Cloth XPBD, Rigid Bodies & Particles (aether_physics) | `PARITY_VERIFIED` | `P1` | `crates/aether_physics` |
| `volumes.sparse_sdf_smoke` | Sparse SDF, Surface Nets & Smoke Grid (aether_volumes) | `PARITY_VERIFIED` | `P1` | `crates/aether_volumes` |
| `sculpt.brushes_symmetry` | Sculpt Brush Engine (aether_sculpt) | `PARITY_VERIFIED` | `P1` | `crates/aether_sculpt` |
| `core.depsgraph_incremental` | Incremental Dirty-Flag Depsgraph (aether_depsgraph) | `PARITY_VERIFIED` | `P1` | `crates/aether_depsgraph` |
| `compositor.image_ops` | Linear Float Compositor (aether_compositor) | `PARITY_VERIFIED` | `P2` | `crates/aether_compositor` |
| `sequencer.timeline` | VSE Timeline (aether_sequencer) | `PARITY_VERIFIED` | `P2` | `crates/aether_sequencer` |
| `audio.pcm_wav_lipsync` | Audio PCM, WAV & Lip-Sync RMS (aether_audio) | `PARITY_VERIFIED` | `P2` | `crates/aether_audio` |
| `cinematics.framing_continuity` | Cinematic Hierarchy & Framing Analysis (aether_cinematics) | `PARITY_VERIFIED` | `P2` | `crates/aether_cinematics` |
| `compat.bpy_safe_parser` | Sandboxed bpy.ops Parser (aether_python) | `TESTED` | `P1` | `crates/aether_python` |
| `ui.ai_supervision_panel` | AI Supervision Web Panel (aether_ui) | `TESTED` | `P1` | `crates/aether_ui` |
| `io.blend_writer_v5` | BLENDER 5.2.2 .blend Native Writer (aether_dna::writer) | `PARITY_VERIFIED` | `P0` | `crates/aether_dna::writer` |
| `io.glb_ply_roundtrip` | glTF 2.0 (.glb) & PLY Full Round-Trip (aether_io) | `PARITY_VERIFIED` | `P1` | `crates/aether_io` |
| `rigging.constraints_drivers` | Rig Constraints & Safe Drivers (aether_rigging::constraints) | `PARITY_VERIFIED` | `P1` | `crates/aether_rigging::constraints` |
| `materials.shader_graph` | Procedural ShaderNodeTree Evaluator (aether_materials::shader_graph) | `PARITY_VERIFIED` | `P1` | `crates/aether_materials::shader_graph` |
| `io.usda_roundtrip` | ASCII USD (.usda 1.0) Import/Export (aether_io::usda) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::usda` |
| `io.openexr_f32` | OpenEXR v2 Scanline Float32 Writer/Reader (aether_io::exr) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::exr` |
| `io.blend_scene_writer_v5` | BLENDER 5.2.2 Scene Metadata Writer (aether_dna::writer) | `PARITY_VERIFIED` | `P0` | `crates/aether_dna::writer` |
| `rna.registry_codegen` | Auto-Generated RNA Registry (aether_rna — 4,012 structs) | `PARITY_VERIFIED` | `P0` | `crates/aether_rna` |
| `io.exr_rgba_f16` | OpenEXR v2 RGBA Half-Float Writer (aether_io::exr) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::exr` |
| `io.fbx_ascii_export` | ASCII FBX 7.4 Exporter (aether_io::fbx) | `PARITY_VERIFIED` | `P2` | `crates/aether_io::fbx` |
| `io.scene_glb_multi` | Multi-Object glTF 2.0 Scene Exporter (aether_io) | `PARITY_VERIFIED` | `P1` | `crates/aether_io` |
| `io.scene_usda_multi` | Multi-Object ASCII USD Scene Exporter (aether_io::usda) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::usda` |
| `io.blend_multi_writer_v5` | Multi-Object Zstd .blend Writer (aether_dna::writer) | `PARITY_VERIFIED` | `P0` | `crates/aether_dna::writer::write_multi_mesh_blend_v5` |
| `io.exr_multilayer_aov` | Multi-Layer AOV OpenEXR v2 Writer (aether_io::exr) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::exr::export_exr_multilayer_f32` |
| `io.fbx_binary_export` | Binary FBX 7.4 Exporter (aether_io::fbx_binary) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::fbx_binary::export_fbx_binary` |
| `io.fbx_binary_import` | Binary FBX 7.4 Importer (aether_io::fbx_binary) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::fbx_binary::import_fbx_binary` |
| `io.blend_modifiers_writer_v5` | Live ModifierData .blend Writer (aether_dna::writer) | `PARITY_VERIFIED` | `P0` | `crates/aether_dna::writer::write_mesh_with_modifiers_blend_v5` |
| `io.glb_pbr_anim` | glTF 2.0 PBR Materials & Keyframe Anim (aether_io::gltf_pbr) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::gltf_pbr::export_scene_glb_pbr_anim` |
| `io.usda_materials` | USD 1.0 UsdPreviewSurface Materials (aether_io::usda) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::usda::export_scene_usda_with_materials` |
| `io.glb_rigged_skin_anim` | glTF 2.0 Rigged Skin & Bone Animation (aether_io::gltf_skin) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::gltf_skin::export_skinned_glb` |
| `io.blend_rig_action_writer_v5` | Armature, Bone & Action .blend Writer (aether_dna::writer_rig) | `PARITY_VERIFIED` | `P0` | `crates/aether_dna::writer_rig::write_armature_action_blend_v5` |
| `io.openexr_rle_f32` | OpenEXR v2 RLE-Compressed Float32 Writer/Reader (aether_io::exr_rle) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::exr_rle` |
| `rna.core_properties_schema` | Complete Typed RNA Property Schemas (aether_rna::generated_props — 76,856 / 76,856) | `PARITY_VERIFIED` | `P0` | `crates/aether_rna::generated_props` |
| `io.fbx_binary_uv_normals` | Binary FBX 7.4 Normals & UVs (aether_io::fbx_binary) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::fbx_binary::export_fbx_binary` |
| `io.glb_embedded_png_texture` | glTF 2.0 Embedded PNG Texture (aether_io::gltf_tex) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::gltf_tex::export_textured_glb` |
| `io.mdd_point_cache` | NewTek MDD Point Cache Reader/Writer (aether_io::mdd) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::mdd` |
| `io.pc2_point_cache` | Point Cache 2 (.pc2) Reader/Writer (aether_io::pc2) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::pc2` |
| `io.blend_fcurve_action_writer_v5` | Live Action + FCurve + BezTriple .blend Writer (aether_dna::writer_anim) | `PARITY_VERIFIED` | `P0` | `crates/aether_dna::writer_anim::write_action_fcurve_blend_v5` |
| `io.exr_zip` | OpenEXR v2 ZIP (compression=3) LZ77+Fixed-Huffman Writer (aether_io::exr_zip) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::exr_zip` |
| `io.blend_multi_fcurve_writer_v5` | Multi-Channel FCurve .blend Writer (aether_dna::writer_anim) | `PARITY_VERIFIED` | `P0` | `crates/aether_dna::writer_anim::write_action_multi_fcurve_blend_v5` |
| `io.alembic_ogawa_import` | Alembic Ogawa (.abc) Pure-Rust Importer (aether_io::alembic) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::alembic::import_alembic_ogawa` |
| `io.alembic_ogawa_export` | Alembic Ogawa (.abc) Pure-Rust Exporter (aether_io::alembic) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::ogawa_scene::export_ogawa_scene` |
| `io.openvdb_header` | OpenVDB (.vdb) Reader & Sparse 8x8x8 Float Writer (aether_io::openvdb) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::openvdb` |
| `io.blend_combined_writer_v5` | Combined Mesh+Modifier+Armature+MultiFCurve .blend Writer (aether_dna::writer_combined) | `PARITY_VERIFIED` | `P0` | `crates/aether_dna::writer_combined::write_combined_scene_blend_v5` |
| `io.exr_multilayer_zip` | OpenEXR v2 Multi-Layer AOV ZIP Writer (aether_io::exr_zip) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::exr_zip::export_exr_multilayer_f32_zip` |
| `io.usdc_header` | Pixar USD Crate (.usdc 0.8) Full Binary Mesh Decoder (aether_io::usdc) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::usdc::import_usdc_binary` |
| `io.glb_morph_targets` | glTF 2.0 Binary Morph Targets / ShapeKeys Exporter (aether_io::gltf_skin) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::gltf_skin::export_morph_glb` |
| `io.fbx_skinned_binary` | Autodesk FBX 7.4 Binary Skinned Armature Exporter (aether_io::fbx_binary) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::fbx_binary::export_skinned_fbx_binary` |
| `io.fbx_zlib_inflate` | Pure-Rust RFC 1950/1951 zlib/DEFLATE Inflate + FBX Zlib Import (aether_io::inflate) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::inflate::zlib_decompress` |
| `io.exr_zip_import` | OpenEXR v2 ZIP Float32 Importer (aether_io::exr_zip) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::exr_zip::import_exr_rgb_f32_zip` |
| `io.openvdb_multi_leaf` | OpenVDB Multi-Leaf Sparse Grid Writer (aether_io::openvdb) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::openvdb::write_vdb_multi_leaf_float_grid` |
| `io.fbx_anim_binary` | Autodesk FBX 7.4 Binary Animated Keyframes Exporter (aether_io::fbx_binary) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::fbx_binary::export_animated_fbx_binary` |
| `io.alembic_ogawa_multi_mesh` | Alembic Ogawa Multi-Mesh + Normals + UV Importer (aether_io::alembic) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::alembic::import_alembic_ogawa_meshes` |
| `io.usdc_writer` | Pixar USD Crate (.usdc 0.8.0) Standalone Binary Writer (aether_io::usdc) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::usdc::export_usdc_binary` |
| `io.usdc_multi_prim_writer` | Pixar USD Crate (.usdc 0.8.0) Multi-Prim Scene Writer (aether_io::usdc) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::usdc::export_usdc_binary_scene` |
| `io.exr_multilayer_zip_import` | OpenEXR v2 MultiLayer/MultiPart ZIP Importer (aether_io::exr_zip) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::exr_zip::import_exr_multipart_zip` |
| `io.exr_f16_import` | OpenEXR RGBA Half-Float Importer (aether_io::exr) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::exr::import_exr_rgba_f16` |
| `io.fbx_trs_anim_binary` | Autodesk FBX 7.4 Binary Full TRS Keyframes Exporter (aether_io::fbx_binary) | `PARITY_VERIFIED` | `P1` | `crates/aether_io::fbx_binary::export_animated_trs_fbx_binary` |
| `modifier.grease_pencil_vertex_weight_proximity` | Modifier: Vertex Weight Proximity (GREASE_PENCIL_VERTEX_WEIGHT_PROXIMITY) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::grease_pencil_vertex_weight_proximity` |
| `modifier.data_transfer` | Modifier: Data Transfer (DATA_TRANSFER) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::data_transfer` |
| `modifier.mesh_cache` | Modifier: Mesh Cache (MESH_CACHE) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::mesh_cache` |
| `modifier.mesh_sequence_cache` | Modifier: Mesh Sequence Cache (MESH_SEQUENCE_CACHE) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::mesh_sequence_cache` |
| `modifier.normal_edit` | Modifier: Normal Edit (NORMAL_EDIT) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::normal_edit` |
| `modifier.weighted_normal` | Modifier: Weighted Normal (WEIGHTED_NORMAL) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::weighted_normal` |
| `modifier.uv_project` | Modifier: UV Project (UV_PROJECT) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::uv_project` |
| `modifier.uv_warp` | Modifier: UV Warp (UV_WARP) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::uv_warp` |
| `modifier.vertex_weight_edit` | Modifier: Vertex Weight Edit (VERTEX_WEIGHT_EDIT) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::vertex_weight_edit` |
| `modifier.vertex_weight_mix` | Modifier: Vertex Weight Mix (VERTEX_WEIGHT_MIX) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::vertex_weight_mix` |
| `modifier.vertex_weight_proximity` | Modifier: Vertex Weight Proximity (VERTEX_WEIGHT_PROXIMITY) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::vertex_weight_proximity` |
| `modifier.grease_pencil_color` | Modifier: Hue/Saturation (GREASE_PENCIL_COLOR) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::grease_pencil_color` |
| `modifier.grease_pencil_tint` | Modifier: Tint (GREASE_PENCIL_TINT) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::grease_pencil_tint` |
| `modifier.grease_pencil_opacity` | Modifier: Opacity (GREASE_PENCIL_OPACITY) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::grease_pencil_opacity` |
| `modifier.grease_pencil_vertex_weight_angle` | Modifier: Vertex Weight Angle (GREASE_PENCIL_VERTEX_WEIGHT_ANGLE) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::grease_pencil_vertex_weight_angle` |
| `modifier.grease_pencil_time` | Modifier: Time Offset (GREASE_PENCIL_TIME) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::grease_pencil_time` |
| `modifier.grease_pencil_texture` | Modifier: Texture Mapping (GREASE_PENCIL_TEXTURE) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::grease_pencil_texture` |
| `modifier.array` | Modifier: Array (ARRAY) | `PARITY_VERIFIED` | `P1` | `crates/aether_modifiers::array` |
| `modifier.bevel` | Modifier: Bevel (BEVEL) | `PARITY_VERIFIED` | `P1` | `crates/aether_modifiers::bevel` |
| `modifier.boolean` | Modifier: Boolean (BOOLEAN) | `PARITY_VERIFIED` | `P1` | `crates/aether_modifiers::boolean` |
| `modifier.build` | Modifier: Build (BUILD) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::build` |
| `modifier.decimate` | Modifier: Decimate (DECIMATE) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::decimate` |
| `modifier.edge_split` | Modifier: Edge Split (EDGE_SPLIT) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::edge_split` |
| `modifier.nodes` | Modifier: Geometry Nodes (NODES) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::nodes` |
| `modifier.mask` | Modifier: Mask (MASK) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::mask` |
| `modifier.mirror` | Modifier: Mirror (MIRROR) | `PARITY_VERIFIED` | `P1` | `crates/aether_modifiers::mirror` |
| `modifier.mesh_to_volume` | Modifier: Mesh to Volume (MESH_TO_VOLUME) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::mesh_to_volume` |
| `modifier.multires` | Modifier: Multiresolution (MULTIRES) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::multires` |
| `modifier.remesh` | Modifier: Remesh (REMESH) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::remesh` |
| `modifier.screw` | Modifier: Screw (SCREW) | `PARITY_VERIFIED` | `P1` | `crates/aether_modifiers::screw` |
| `modifier.skin` | Modifier: Skin (SKIN) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::skin` |
| `modifier.solidify` | Modifier: Solidify (SOLIDIFY) | `PARITY_VERIFIED` | `P1` | `crates/aether_modifiers::solidify` |
| `modifier.subsurf` | Modifier: Subdivision Surface (SUBSURF) | `PARITY_VERIFIED` | `P1` | `crates/aether_modifiers::subsurf` |
| `modifier.triangulate` | Modifier: Triangulate (TRIANGULATE) | `PARITY_VERIFIED` | `P1` | `crates/aether_modifiers::triangulate` |
| `modifier.volume_to_mesh` | Modifier: Volume to Mesh (VOLUME_TO_MESH) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::volume_to_mesh` |
| `modifier.weld` | Modifier: Weld (WELD) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::weld` |
| `modifier.wireframe` | Modifier: Wireframe (WIREFRAME) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::wireframe` |
| `modifier.grease_pencil_array` | Modifier: Array (GREASE_PENCIL_ARRAY) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::grease_pencil_array` |
| `modifier.grease_pencil_build` | Modifier: Build (GREASE_PENCIL_BUILD) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::grease_pencil_build` |
| `modifier.grease_pencil_length` | Modifier: Length (GREASE_PENCIL_LENGTH) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::grease_pencil_length` |
| `modifier.lineart` | Modifier: Line Art (LINEART) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::lineart` |
| `modifier.grease_pencil_mirror` | Modifier: Mirror (GREASE_PENCIL_MIRROR) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::grease_pencil_mirror` |
| `modifier.grease_pencil_multiply` | Modifier: Multiple Strokes (GREASE_PENCIL_MULTIPLY) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::grease_pencil_multiply` |
| `modifier.grease_pencil_simplify` | Modifier: Simplify (GREASE_PENCIL_SIMPLIFY) | `PARITY_VERIFIED` | `P2` | `crates/aether_modifiers::grease_pencil_simplify` |
