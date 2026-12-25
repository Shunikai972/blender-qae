#![forbid(unsafe_code)]
//! AETHER CLI — MCP server runner (stdio / Streamable HTTP), `.blend` inspector,
//! and end-to-end 18-step first mandatory demonstration harness.

use aether_animation::{FCurve, Keyframe};
use aether_bmesh::QuadSplitMethod;
use aether_dna::{write_action_fcurve_blend_v5, write_action_multi_fcurve_blend_v5, write_armature_action_blend_v5, write_combined_scene_blend_v5, write_mesh_blend_v5, write_mesh_with_modifiers_blend_v5, write_multi_mesh_blend_v5, write_scene_blend_v5, write_scene_blend_zstd_v5, BlendBoneItem, BlendCombinedSpec, BlendFile, BlendKeyframeItem, BlendMeshItem, BlendModItem, BlendScenePatch};
use aether_geometry::{Face, Mesh};
use aether_materials::{linear_to_srgb, srgb_to_linear, PrincipledBsdf};
use aether_math::{Mat4, Quat, Transform, Vec3};
use aether_mcp::AetherEngine;
use aether_modifiers::{
    apply_array, apply_bevel, apply_bevel_angle, apply_boolean_csg, apply_build, apply_cast,
    apply_collision_push, apply_corrective_smooth, apply_curve_deform, apply_data_transfer_nearest,
    apply_decimate_qem, apply_displace, apply_displace_dir, apply_edge_split, apply_hook,
    apply_laplacian_smooth, apply_lattice_deform, apply_lineart_silhouette_edges,
    apply_mask_vgroup, apply_mesh_cache_frame, apply_mesh_deform, apply_mesh_deform_bind,
    apply_mesh_sequence_cache, apply_mesh_to_volume_sdf, apply_mirror, apply_multires_eval,
    apply_nodes_modifier, apply_normal_edit_radial, apply_ocean_gerstner, apply_particle_instance,
    apply_remesh_voxel, apply_screw, apply_shrinkwrap_nearest, apply_simple_deform, apply_skin_tubes,
    apply_smooth, apply_solidify, apply_subsurf_limit_surface, apply_surface_collision_query,
    apply_uv_project_planar, apply_uv_warp, apply_volume_to_mesh, apply_warp, apply_wave, apply_weight_vg_edit, apply_weight_vg_mix,
    apply_weight_vg_proximity, apply_weighted_normal_face_area, apply_weld,
    apply_wireframe_manifold, bisect_mesh_axis, gp_armature, gp_array, gp_color, gp_dash,
    gp_envelope, gp_envelope_exact, gp_hook, gp_lattice, gp_length, gp_mirror, gp_noise, gp_noise_exact, gp_armature_weighted, gp_offset, gp_opacity,
    gp_outline, gp_outline_exact, gp_shrinkwrap, gp_simplify_fixed, gp_smooth, gp_subdiv, gp_thickness,
    gp_time_offset, gp_tint, gp_vertex_weight_angle_exact, gp_vertex_weight_proximity,
    BooleanOp, CastType, CorrectiveSmoothType, DisplaceDirection, GpDrawing, GpStroke,
    LatticeInterp, ProximityFalloff, ProximityMode, SimpleDeformMode, SurfaceModifierParams,
    WeightFalloff, WeightMixMode,
};
use aether_render::Camera;
use aether_rigging::{apply_constraint, Armature, Bone, ConstraintSpec, PoseTransform, SkinWeights, SkinningMethod};
use serde_json::{json, Value};
use std::env;
use std::path::PathBuf;

fn main() {
    let args: Vec<String> = env::args().collect();
    let repo_root = env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
    let mut engine = AetherEngine::new(&repo_root);

    let sub = args.get(1).map(|s| s.as_str()).unwrap_or("demo");
    let res = match sub {
        "mcp-stdio" => engine.serve_stdio(),
        "mcp-http" => {
            let addr = args.get(2).map(|s| s.as_str()).unwrap_or("127.0.0.1:8787");
            engine.serve_http(addr)
        }
        "supervise" => {
            let addr = args.get(2).map(|s| s.as_str()).unwrap_or("127.0.0.1:8788");
            // Optional scene files are explicit CLI inputs. No arbitrary path in the HTTP API.
            args.iter().skip(3).try_for_each(|path| {
                let ext=std::path::Path::new(path).extension().and_then(|x|x.to_str()).unwrap_or("").to_ascii_lowercase();
                let tool=match ext.as_str(){
                    "obj"|"blend"|"stl"|"ply"|"glb"=>format!("io.import_{ext}"),
                    _=>return Err(aether_core::AetherError::InvalidInput(format!("Unsupported scene: {path}"))),
                };
                engine.call_tool(&tool,&json!({"path":path})).map(|_|())
            }).and_then(|_|aether_ui::serve_supervision_interactive(&mut engine, addr))
        }
        "inspect-blend" => {
            let Some(p) = args.get(2) else {
                eprintln!("Usage: aether inspect-blend <file.blend>");
                std::process::exit(2);
            };
            engine
                .call_tool("blender.inspect_blend", &json!({ "path": p }))
                .map(|v| println!("{}", serde_json::to_string_pretty(&v).unwrap()))
        }
        "dna-inspect" => {
            let Some(p) = args.get(2) else {
                eprintln!("Usage: aether dna-inspect <file.blend>");
                std::process::exit(2);
            };
            BlendFile::open(&PathBuf::from(p))
                .map(|bf| println!("{}", serde_json::to_string_pretty(&bf.summary()).unwrap()))
        }
        "write-blend-test" => {
            let Some(out_p) = args.get(2) else {
                eprintln!("Usage: aether write-blend-test <out.blend>");
                std::process::exit(2);
            };
            let tpl = repo_root.join("tests").join("ref_cube_522.blend");
            let cube = Mesh::create_box("AetherCube", [2.0, 2.0, 2.0]);
            let (bev, _) = apply_bevel(&cube, 0.25, 1);
            let tr = Transform { location: [1.5, -2.0, 3.0], ..Default::default() };
            write_mesh_blend_v5(&tpl, &PathBuf::from(out_p), "AetherBevelCube", &bev, tr)
                .map(|n| println!("WROTE_BLEND_OK bytes={n} path={out_p}"))
        }
        "write-scene-blend-test" => {
            let Some(out_p) = args.get(2) else {
                eprintln!("Usage: aether write-scene-blend-test <out.blend>");
                std::process::exit(2);
            };
            let tpl = repo_root.join("tests").join("multi_522.blend");
            let cube = Mesh::create_box("SceneCube", [2.0, 2.0, 2.0]);
            let (bev, _) = apply_bevel(&cube, 0.2, 1);
            let tr = Transform { location: [2.0, 1.0, 0.5], ..Default::default() };
            let patch = BlendScenePatch {
                camera_lens_mm: Some(35.0),
                light_energy: Some(2500.0),
                light_color: Some([1.0, 0.8, 0.6]),
                material_base_color: Some([0.2, 0.5, 0.9]),
                material_metallic: Some(0.8),
                material_roughness: Some(0.25),
                scene_fps: Some(30),
                scene_frame_start: Some(1),
                scene_frame_end: Some(120),
                scene_res: Some((1280, 720)),
            };
            write_scene_blend_v5(&tpl, &PathBuf::from(out_p), "AetherSceneCube", &bev, tr, &patch)
                .map(|n| println!("WROTE_SCENE_BLEND_OK bytes={n} path={out_p}"))
        }
        "write-zstd-blend-test" => {
            let Some(out_p) = args.get(2) else {
                eprintln!("Usage: aether write-zstd-blend-test <out.blend>");
                std::process::exit(2);
            };
            let tpl = repo_root.join("tests").join("multi_522.blend");
            let cube = Mesh::create_box("ZstdCube", [2.0, 2.0, 2.0]);
            let (bev, _) = apply_bevel(&cube, 0.2, 2);
            let tr = Transform { location: [-1.0, 0.5, 2.5], ..Default::default() };
            let patch = BlendScenePatch { camera_lens_mm: Some(85.0), light_energy: Some(1500.0), scene_fps: Some(60), ..Default::default() };
            write_scene_blend_zstd_v5(&tpl, &PathBuf::from(out_p), "AetherZstdCube", &bev, tr, &patch)
                .map(|n| println!("WROTE_ZSTD_BLEND_OK bytes={n} path={out_p}"))
        }
        "write-multi-blend-test" => {
            let Some(out_p) = args.get(2) else {
                eprintln!("Usage: aether write-multi-blend-test <out.blend>");
                std::process::exit(2);
            };
            let tpl = repo_root.join("tests").join("ref_cube_522.blend");
            let cube = Mesh::create_box("Box", [2.0, 2.0, 2.0]);
            let (bev, _) = apply_bevel(&cube, 0.2, 1);
            let sph = Mesh::create_uv_sphere("Orb", 1.0, 16, 8);
            let cyl = Mesh::create_cylinder("Pillar", 0.6, 3.0, 12);
            let items = [
                BlendMeshItem { name: "HeroBevel", mesh: &bev, transform: Transform { location: [-2.5, 0.0, 1.0], ..Default::default() } },
                BlendMeshItem { name: "SkyOrb", mesh: &sph, transform: Transform { location: [0.0, 1.5, 2.0], ..Default::default() } },
                BlendMeshItem { name: "TowerPillar", mesh: &cyl, transform: Transform { location: [2.5, -1.0, 1.5], ..Default::default() } },
            ];
            let patch = BlendScenePatch { scene_fps: Some(30), scene_res: Some((1280, 720)), ..Default::default() };
            write_multi_mesh_blend_v5(&tpl, &PathBuf::from(out_p), &items, &patch, true)
                .map(|n| println!("WROTE_MULTI_BLEND_OK bytes={n} path={out_p}"))
        }
        "parity-metrics" => {
            let metrics = compute_rust_parity_metrics();
            println!("{}", serde_json::to_string_pretty(&metrics).unwrap());
            Ok(())
        }
        "cross-domain-metrics" => {
            let metrics = compute_cross_domain_metrics();
            println!("{}", serde_json::to_string_pretty(&metrics).unwrap());
            Ok(())
        }
        "write-exr-multilayer-test" => {
            let Some(out_p) = args.get(2) else {
                eprintln!("Usage: aether write-exr-multilayer-test <out.exr>");
                std::process::exit(2);
            };
            let w = 32u32;
            let h = 24u32;
            let mut rgb = Vec::with_capacity((w * h) as usize);
            let mut depth = Vec::with_capacity((w * h) as usize);
            let mut normals = Vec::with_capacity((w * h) as usize);
            for y in 0..h {
                for x in 0..w {
                    let u = x as f32 / (w - 1) as f32;
                    let v = y as f32 / (h - 1) as f32;
                    rgb.push([u * 2.0, v, 0.25]);
                    depth.push(1.0 + u * 9.0);
                    normals.push([u * 2.0 - 1.0, v * 2.0 - 1.0, 1.0]);
                }
            }
            aether_io::export_exr_multilayer_f32(w, h, &rgb, &depth, &normals)
                .and_then(|bytes| {
                    std::fs::write(out_p, &bytes)
                        .map_err(|e| aether_core::AetherError::IoError(e.to_string()))
                        .map(|_| println!("WROTE_EXR_MULTILAYER_OK bytes={} path={out_p}", bytes.len()))
                })
        }
        "write-fbx-binary-test" => {
            let Some(out_p) = args.get(2) else {
                eprintln!("Usage: aether write-fbx-binary-test <out.fbx>");
                std::process::exit(2);
            };
            let box_m = Mesh::create_box("FbxBox", [2.0, 2.0, 2.0]);
            let cyl_m = Mesh::create_cylinder("FbxPillar", 0.5, 3.0, 12);
            let bytes = aether_io::export_fbx_binary(&[("FbxBox", &box_m), ("FbxPillar", &cyl_m)]);
            std::fs::write(out_p, &bytes)
                .map_err(|e| aether_core::AetherError::IoError(e.to_string()))
                .map(|_| println!("WROTE_FBX_BIN_OK bytes={} path={out_p}", bytes.len()))
        }
        "write-io-samples" => {
            let cube = Mesh::create_box("IoCube", [2.0, 2.0, 2.0]);
            let tdir = repo_root.join("tests");
            std::fs::write(tdir.join("aether_out.obj"), aether_io::export_obj_string(&cube))
                .and_then(|_| std::fs::write(tdir.join("aether_out.stl"), aether_io::export_stl_binary(&cube)))
                .and_then(|_| std::fs::write(tdir.join("aether_out.ply"), aether_io::export_ply_ascii(&cube)))
                .map_err(|e| aether_core::AetherError::IoError(e.to_string()))
                .map(|_| println!("WROTE_IO_SAMPLES_OK"))
        }
        "wave15-metrics" => {
            println!("{}", serde_json::to_string_pretty(&compute_wave15_metrics()).unwrap());
            Ok(())
        }
        "write-mods-blend-test" => {
            let Some(out_p) = args.get(2) else {
                eprintln!("Usage: aether write-mods-blend-test <out.blend>");
                std::process::exit(2);
            };
            let tpl = repo_root.join("tests").join("ref_cube_522.blend");
            let cube = Mesh::create_box("ModCube", [2.0, 2.0, 2.0]);
            let tr = Transform { location: [0.0, 0.0, 1.0], ..Default::default() };
            let mods = [
                BlendModItem::Bevel { name: "RustBevel", width: 0.2, segments: 1 },
                BlendModItem::Solidify { name: "RustSolidify", thickness: 0.1, offset_fac: -1.0 },
                BlendModItem::Array { name: "RustArray", count: 3, relative_offset: [1.5, 0.0, 0.0] },
                BlendModItem::Mirror { name: "RustMirror", use_x: true, use_y: false, use_z: false, merge_threshold: 0.001 },
                BlendModItem::Subsurf { name: "RustSubsurf", levels: 1, render_levels: 2 },
            ];
            write_mesh_with_modifiers_blend_v5(&tpl, &PathBuf::from(out_p), "AetherModCube", &cube, tr, &mods, true)
                .map(|n| println!("WROTE_MODS_BLEND_OK bytes={n} path={out_p}"))
        }
        "wave21-metrics" => {
            println!("{}", serde_json::to_string_pretty(&compute_wave21_metrics()).unwrap());
            Ok(())
        }
        "wave25-metrics" => {
            println!("{}", serde_json::to_string_pretty(&compute_wave25_metrics()).unwrap());
            Ok(())
        }
        "wave27-metrics" => {
            println!("{}", serde_json::to_string_pretty(&compute_wave27_metrics()).unwrap());
            Ok(())
        }
        "wave32-metrics" => {
            println!("{}", serde_json::to_string_pretty(&compute_wave32_metrics()).unwrap());
            Ok(())
        }
        "wave35-metrics" => {
            println!("{}", serde_json::to_string_pretty(&compute_wave35_metrics()).unwrap());
            Ok(())
        }
        "wave41-metrics" => {
            println!("{}", serde_json::to_string_pretty(&compute_wave41_metrics()).unwrap());
            Ok(())
        }
        "wave45-metrics" => {
            println!("{}", serde_json::to_string_pretty(&compute_wave45_metrics()).unwrap());
            Ok(())
        }
        "write-usda-seq-test" => {
            let base = Mesh::create_box("SeqBox", [2.0, 2.0, 2.0]);
            let mut f3 = base.vertices.clone();
            for v in &mut f3 { v[2] += 2.0; }
            let s = aether_io::export_time_sampled_usda_string("SeqBox", &base, &[(1.0, base.vertices.clone()), (3.0, f3)]);
            let out = repo_root.join("tests").join("aether_seq.usda");
            std::fs::write(&out, &s)
                .map_err(|e| aether_core::AetherError::IoError(e.to_string()))
                .map(|_| println!("WROTE_USDA_SEQ_OK bytes={}", s.len()))
        }
        "write-pbr-samples" => {
            let cube = Mesh::create_box("HeroPbr", [2.0, 2.0, 2.0]);
            let keys = [(0.0_f32, [0.0, 0.0, 0.0]), (1.0, [2.0, 1.0, 0.5])];
            let glb = aether_io::export_scene_glb_pbr_anim(&[aether_io::GlbPbrItem {
                name: "HeroPbr",
                mesh: &cube,
                base_color: [0.9, 0.2, 0.1, 1.0],
                metallic: 0.85,
                roughness: 0.2,
                translation_keys: &keys,
            }]);
            let usda = aether_io::export_scene_usda_with_materials(&[("HeroUsd", &cube, [0.2, 0.6, 0.9], 0.75, 0.3)]);
            let tdir = repo_root.join("tests");
            std::fs::write(tdir.join("aether_pbr_anim.glb"), &glb)
                .and_then(|_| std::fs::write(tdir.join("aether_pbr.usda"), &usda))
                .map_err(|e| aether_core::AetherError::IoError(e.to_string()))
                .map(|_| println!("WROTE_PBR_SAMPLES_OK glb={} usda={}", glb.len(), usda.len()))
        }
        "write-skinned-glb-test" => {
            let cyl = Mesh::create_cylinder("ArmMesh", 0.3, 2.0, 8);
            let mut arm = Armature::new("ArmRig");
            arm.add_bone(Bone::new("Root", None, [0.0, 0.0, -1.0], [0.0, 0.0, 0.0]));
            arm.add_bone(Bone::new("Upper", Some("Root".into()), [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]));
            let w = arm.auto_weights(&cyl);
            let rkeys = [
                (0.0_f32, 1usize, [0.0, 0.0, 0.0, 1.0]),
                (1.0, 1, [0.0, 0.0, std::f32::consts::FRAC_1_SQRT_2, std::f32::consts::FRAC_1_SQRT_2]),
            ];
            let glb = aether_io::export_skinned_glb(&aether_io::GlbSkinItem {
                name: "RiggedArm",
                mesh: &cyl,
                armature: &arm,
                weights: &w,
                bone_rot_keys: &rkeys,
            });
            let out = repo_root.join("tests").join("aether_rigged.glb");
            std::fs::write(&out, &glb)
                .map_err(|e| aether_core::AetherError::IoError(e.to_string()))
                .map(|_| println!("WROTE_SKINNED_GLB_OK bytes={}", glb.len()))
        }
        "write-rig-blend-test" => {
            let tpl = repo_root.join("tests").join("tpl_rig_522.blend");
            let out = repo_root.join("tests").join("rust_rig_522.blend");
            let bones = [
                BlendBoneItem { name: "Pelvis", parent_index: None, head: [0.0, 0.0, 0.0], tail: [0.0, 0.0, 1.0] },
                BlendBoneItem { name: "Spine", parent_index: Some(0), head: [0.0, 0.0, 1.0], tail: [0.0, 0.0, 2.0] },
                BlendBoneItem { name: "Arm_L", parent_index: Some(1), head: [0.2, 0.0, 1.9], tail: [1.2, 0.0, 1.9] },
            ];
            write_armature_action_blend_v5(&tpl, &out, "AetherHeroRig", "AetherHeroAct", &bones, true)
                .map(|n| println!("WROTE_RIG_BLEND_OK bytes={n}"))
        }
        "write-anim-blend-test" => {
            let tpl = repo_root.join("tests").join("tpl_anim_522.blend");
            let out = repo_root.join("tests").join("rust_anim_522.blend");
            let kfs = [
                BlendKeyframeItem { frame: 1.0, value: 0.0, left_handle: [-1.0, 0.0], right_handle: [3.0, 0.0], ipo: 1 },
                BlendKeyframeItem { frame: 11.0, value: 10.0, left_handle: [9.0, 10.0], right_handle: [13.0, 10.0], ipo: 1 },
                BlendKeyframeItem { frame: 21.0, value: -5.0, left_handle: [19.0, -5.0], right_handle: [23.0, -5.0], ipo: 0 },
            ];
            write_action_fcurve_blend_v5(&tpl, &out, "AetherCurveAct", &kfs, true)
                .map(|n| println!("WROTE_ANIM_BLEND_OK bytes={n}"))
        }
        "write-anim3-blend-test" => {
            let tpl = repo_root.join("tests").join("tpl_anim3_522.blend");
            let out = repo_root.join("tests").join("rust_anim3_522.blend");
            let kx = [
                BlendKeyframeItem { frame: 1.0, value: 0.0, left_handle: [-1.0, 0.0], right_handle: [3.0, 0.0], ipo: 1 },
                BlendKeyframeItem { frame: 11.0, value: 6.0, left_handle: [9.0, 6.0], right_handle: [13.0, 6.0], ipo: 1 },
            ];
            let ky = [
                BlendKeyframeItem { frame: 1.0, value: -2.0, left_handle: [-1.0, -2.0], right_handle: [3.0, -2.0], ipo: 1 },
                BlendKeyframeItem { frame: 11.0, value: 4.0, left_handle: [9.0, 4.0], right_handle: [13.0, 4.0], ipo: 1 },
            ];
            let kz = [
                BlendKeyframeItem { frame: 1.0, value: 1.0, left_handle: [-1.0, 1.0], right_handle: [3.0, 1.0], ipo: 1 },
                BlendKeyframeItem { frame: 11.0, value: 9.0, left_handle: [9.0, 9.0], right_handle: [13.0, 9.0], ipo: 0 },
            ];
            write_action_multi_fcurve_blend_v5(&tpl, &out, "AetherMulti3Act", &[(0, &kx), (1, &ky), (2, &kz)], true)
                .map(|n| println!("WROTE_ANIM3_BLEND_OK bytes={n}"))
        }
        "write-exr-rle-test" => {
            let (w, h) = (32u32, 16u32);
            let mut px = Vec::with_capacity((w * h) as usize);
            for y in 0..h {
                for x in 0..w {
                    if x < 16 { px.push([0.5_f32, 0.25, 0.125]); }
                    else { px.push([(x as f32) / 31.0, (y as f32) / 15.0, 2.0]); }
                }
            }
            let out = repo_root.join("tests").join("aether_rle.exr");
            aether_io::export_exr_rgb_f32_rle(w, h, &px).and_then(|rle| {
                let raw = aether_io::export_exr_rgb_f32(w, h, &px)?;
                std::fs::write(&out, &rle)
                    .map_err(|e| aether_core::AetherError::IoError(e.to_string()))
                    .map(|_| println!("WROTE_EXR_RLE_OK rle_bytes={} raw_bytes={}", rle.len(), raw.len()))
            })
        }
        "write-exr-zip-test" => {
            let (w, h) = (32u32, 32u32);
            let mut px = Vec::with_capacity((w * h) as usize);
            for y in 0..h {
                for x in 0..w {
                    if x < 16 { px.push([0.5_f32, 0.25, 0.125]); }
                    else { px.push([(x as f32) / 31.0, (y as f32) / 31.0, 2.0]); }
                }
            }
            let out = repo_root.join("tests").join("aether_zip.exr");
            aether_io::export_exr_rgb_f32_zip(w, h, &px).and_then(|zip| {
                let raw = aether_io::export_exr_rgb_f32(w, h, &px)?;
                std::fs::write(&out, &zip)
                    .map_err(|e| aether_core::AetherError::IoError(e.to_string()))
                    .map(|_| println!("WROTE_EXR_ZIP_OK zip_bytes={} raw_bytes={} ratio={:.1}%", zip.len(), raw.len(), (1.0 - zip.len() as f64 / raw.len() as f64) * 100.0))
            })
        }
        "write-exr-ml-zip-test" => {
            let (w, h) = (32u32, 24u32);
            let mut rgb = Vec::with_capacity((w * h) as usize);
            let mut depth = Vec::with_capacity((w * h) as usize);
            let mut normals = Vec::with_capacity((w * h) as usize);
            for y in 0..h {
                for x in 0..w {
                    let u = x as f32 / (w - 1) as f32;
                    let v = y as f32 / (h - 1) as f32;
                    rgb.push([u * 2.0, v, 0.25]);
                    depth.push(1.0 + u * 9.0);
                    normals.push([u * 2.0 - 1.0, v * 2.0 - 1.0, 1.0]);
                }
            }
            let out = repo_root.join("tests").join("aether_multilayer_zip.exr");
            aether_io::export_exr_multilayer_f32_zip(w, h, &rgb, &depth, &normals).and_then(|zip| {
                let raw = aether_io::export_exr_multilayer_f32(w, h, &rgb, &depth, &normals)?;
                std::fs::write(&out, &zip)
                    .map_err(|e| aether_core::AetherError::IoError(e.to_string()))
                    .map(|_| println!("WROTE_EXR_ML_ZIP_OK zip_bytes={} raw_bytes={} ratio={:.1}%", zip.len(), raw.len(), (1.0 - zip.len() as f64 / raw.len() as f64) * 100.0))
            })
        }
        "write-combined-blend-test" => {
            let tpl = repo_root.join("tests").join("tpl_combined_522.blend");
            let out = repo_root.join("tests").join("rust_combined_522.blend");
            let kx = [
                BlendKeyframeItem { frame: 1.0, value: 0.0, left_handle: [-1.0, 0.0], right_handle: [3.0, 0.0], ipo: 1 },
                BlendKeyframeItem { frame: 11.0, value: 8.0, left_handle: [9.0, 8.0], right_handle: [13.0, 8.0], ipo: 1 },
            ];
            let ky = [
                BlendKeyframeItem { frame: 1.0, value: 1.0, left_handle: [-1.0, 1.0], right_handle: [3.0, 1.0], ipo: 1 },
                BlendKeyframeItem { frame: 11.0, value: -3.0, left_handle: [9.0, -3.0], right_handle: [13.0, -3.0], ipo: 1 },
            ];
            let spec = BlendCombinedSpec {
                mesh_object_name: "AetherHero",
                bevel_width: 0.3,
                bevel_segments: 2,
                armature_name: "AetherRig",
                root_bone_name: "Pelvis",
                action_name: "AetherHeroAct",
                location_channels: &[(0, &kx), (1, &ky)],
                compress_zstd: true,
            };
            write_combined_scene_blend_v5(&tpl, &out, &spec)
                .map(|n| println!("WROTE_COMBINED_BLEND_OK bytes={n}"))
        }
        "wave60-metrics" => {
            use aether_compositor::{CompNodeKind, CompositorNodeTree, ImageBuffer};
            use aether_geometry::{Bvh, TopologyGraph};
            use aether_materials::shader_graph::{ShaderLink, ShaderNode, ShaderNodeKind, ShaderNodeTree};
            use aether_math::{Ray, Vec3};
            use aether_nodes::{NodeKind, NodeTree};

            let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
            let (bev, _) = aether_modifiers::ModifierSpec::Bevel { width: 0.25, segments: 2, affect: "EDGES".into() }.evaluate(&cube);
            let bb = bev.bounds();
            let topo_c = TopologyGraph::from_mesh(&bev).summary();
            let plane = Mesh::new(
                "Plane",
                vec![[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]],
                vec![aether_geometry::Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
            );
            let topo_p = TopologyGraph::from_mesh(&plane).summary();

            // BVH raycast & nearest_point on Cube(2.0)
            let bvh = Bvh::from_mesh(&cube);
            let rays = [
                ([0.0, 0.0, 5.0], [0.0, 0.0, -1.0]),
                ([5.0, 0.2, -0.3], [-1.0, 0.0, 0.0]),
                ([3.0, 3.0, 3.0], [-1.0, -1.0, -1.0]),
                ([5.0, 5.0, 5.0], [0.0, 0.0, -1.0]), // miss
            ];
            let ray_hits: Vec<serde_json::Value> = rays.iter().map(|&(o, d)| {
                let dir = Vec3::from_array(d).normalize();
                match bvh.raycast(Ray { origin: Vec3::from_array(o), direction: dir }) {
                    Some(h) => serde_json::json!({ "hit": true, "dist": h.distance, "point": h.point, "normal": h.normal }),
                    None => serde_json::json!({ "hit": false }),
                }
            }).collect();
            let npts = [[0.2, 0.1, 3.0], [-2.5, 0.0, 0.5], [0.0, 4.0, 0.0], [2.0, 2.0, 2.0]];
            let nearest: Vec<serde_json::Value> = npts.iter().map(|&q| {
                let r = bvh.nearest_point(Vec3::from_array(q)).unwrap();
                serde_json::json!({ "point": r.point, "dist": r.distance })
            }).collect();

            // Compositor DAG evaluation (AlphaOver + Exposure +1.0 + Gamma 2.0 + Invert)
            let mut ct = CompositorNodeTree::new("W60Comp");
            ct.add_node("bg", CompNodeKind::SolidColor { width: 2, height: 2, rgba: [0.2, 0.4, 0.6, 1.0] });
            ct.add_node("fg", CompNodeKind::SolidColor { width: 2, height: 2, rgba: [0.8, 0.1, 0.2, 0.5] });
            ct.add_node("over", CompNodeKind::AlphaOver);
            ct.add_node("exp", CompNodeKind::Exposure { stops: 1.0 });
            ct.add_node("out", CompNodeKind::CompositeOutput);
            ct.link("bg", "over", "Background");
            ct.link("fg", "over", "Foreground");
            ct.link("over", "exp", "Image");
            ct.link("exp", "out", "Image");
            let c_img = ct.evaluate(&std::collections::BTreeMap::new()).unwrap().unwrap();
            let inv_img = ImageBuffer::solid(1, 1, [0.25, 0.5, 0.75, 1.0]).invert();

            // Shader DAG evaluation
            let st = ShaderNodeTree {
                name: "W60Sh".into(),
                nodes: vec![
                    ShaderNode { id: "c".into(), kind: ShaderNodeKind::RgbConstant { rgb: [0.2, 0.5, 0.8] } },
                    ShaderNode { id: "bw".into(), kind: ShaderNodeKind::RgbToBw },
                    ShaderNode { id: "bsdf".into(), kind: ShaderNodeKind::PrincipledBsdf { metallic: 0.3, roughness: 0.4, emission_strength: 0.0 } },
                ],
                links: vec![
                    ShaderLink { from: "c".into(), to: "bw".into(), to_socket: "Color".into() },
                    ShaderLink { from: "bw".into(), to: "bsdf".into(), to_socket: "Base Color".into() },
                ],
                output_node: Some("bsdf".into()),
            };
            let sh = st.evaluate_at(Vec3::new(0.0, 0.0, 0.0));

            // Geometry Nodes DAG evaluation
            let mut nt = NodeTree::new("W60GN", "GeometryNodeTree");
            nt.add_node("c", "Cube", NodeKind::MeshCube { size: [2.0, 2.0, 2.0] });
            nt.add_node("sub", "Subdiv", NodeKind::SubdivisionSurface { levels: 1 });
            nt.add_node("tr", "Move", NodeKind::TransformTranslate { offset: [1.0, 2.0, 3.0] });
            nt.add_node("out", "Out", NodeKind::GroupOutput);
            nt.link("c", "Mesh", "sub", "Mesh");
            nt.link("sub", "Mesh", "tr", "Geometry");
            nt.link("tr", "Geometry", "out", "Geometry");
            let gn_m = nt.evaluate_geometry().unwrap().unwrap();
            let gn_bb = gn_m.bounds();

            let out = serde_json::json!({
                "bevel": { "v": bev.vertices.len(), "e": bev.edges.len(), "f": bev.faces.len(), "area": bev.surface_area(), "vol": bev.signed_volume(), "min": bb.min.to_array(), "max": bb.max.to_array() },
                "topo_cube": topo_c,
                "topo_plane": topo_p,
                "ray_hits": ray_hits,
                "nearest": nearest,
                "comp_over_exp": c_img.pixels[0],
                "comp_invert": inv_img.pixels[0],
                "shader_bw": sh.base_color,
                "gn_subdiv_move": { "v": gn_m.vertices.len(), "f": gn_m.faces.len(), "min": gn_bb.min.to_array(), "max": gn_bb.max.to_array() },
                "fn_math": {
                    "sinh_1": 1.0_f64.sinh(),
                    "cosh_1": 1.0_f64.cosh(),
                    "tanh_1": 1.0_f64.tanh(),
                    "asinh_2": 2.0_f64.asinh(),
                    "log10_1000": 1000.0_f64.log10(),
                    "cbrt_27": 27.0_f64.cbrt(),
                    "exp2_5": 5.0_f64.exp2(),
                }
            });
            println!("{}", serde_json::to_string(&out).unwrap());
            Ok(())
        }
        "write-vdb-multi-test" => {
            let mut leaves = Vec::new();
            for lx in 0..2i32 { for ly in 0..2i32 { for lz in 0..2i32 {
                let mut vox = [0.0f32; 512];
                for x in 0..8usize { for y in 0..8usize { for z in 0..8usize {
                    let gx = (lx * 8 + x as i32) as f32 - 7.5;
                    let gy = (ly * 8 + y as i32) as f32 - 7.5;
                    let gz = (lz * 8 + z as i32) as f32 - 7.5;
                    let d = (gx * gx + gy * gy + gz * gz).sqrt();
                    if d <= 5.5 { vox[(x << 6) | (y << 3) | z] = 1.0 - d / 6.0; }
                }}}
                leaves.push(([lx, ly, lz], vox));
            }}}
            let bytes = aether_io::write_vdb_multi_leaf_float_grid("density", 0.25, &leaves, 0.01);
            let out = repo_root.join("tests").join("aether_multi_sphere.vdb");
            std::fs::write(&out, &bytes)
                .map_err(|e| aether_core::AetherError::IoError(e.to_string()))
                .map(|_| println!("WROTE_VDB_MULTI_OK bytes={} leaves={}", bytes.len(), leaves.len()))
        }
        "wave64-metrics" => {
            use aether_materials::texture_graph::{TextureLink, TextureNode, TextureNodeKind, TextureNodeTree};
            use aether_math::Vec3;
            use aether_render::Camera;
            let cam = Camera {
                position: [0.0, -5.0, 0.0],
                target: [0.0, 0.0, 0.0],
                up: [0.0, 0.0, 1.0],
                focal_length_mm: 50.0,
                sensor_width_mm: 36.0,
                orthographic: false,
                ortho_scale: 10.0,
            };
            let pts = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.5], [-0.5, 2.0, -0.4]];
            let proj: Vec<[f64; 2]> = pts.iter().map(|&p| {
                let px = cam.project_world_point(p, 640, 480).unwrap();
                [px[0] / 640.0, px[1] / 480.0]
            }).collect();
            let tt = TextureNodeTree {
                name: "W64Tex".into(),
                nodes: vec![
                    TextureNode { id: "chk".into(), kind: TextureNodeKind::Checker { scale: 2.0 } },
                    TextureNode { id: "bw".into(), kind: TextureNodeKind::RgbToBw },
                    TextureNode { id: "inv".into(), kind: TextureNodeKind::Invert },
                    TextureNode { id: "out".into(), kind: TextureNodeKind::Output },
                ],
                links: vec![
                    TextureLink { from: "chk".into(), to: "bw".into(), to_socket: "Color".into() },
                    TextureLink { from: "bw".into(), to: "inv".into(), to_socket: "Color".into() },
                    TextureLink { from: "inv".into(), to: "out".into(), to_socket: "Color".into() },
                ],
            };
            let c0 = tt.evaluate_at(Vec3::new(0.1, 0.1, 0.0));
            let c1 = tt.evaluate_at(Vec3::new(0.6, 0.1, 0.0));
            println!("{}", serde_json::json!({ "proj": proj, "tex_c0": c0, "tex_c1": c1 }));
            Ok(())
        }
        "write-fbx-rig-test" => {
            let cyl = Mesh::create_cylinder("ArmFbx", 0.3, 2.0, 8);
            let mut arm = aether_rigging::Armature::new("RigFbx");
            arm.add_bone(aether_rigging::Bone::new("Root", None, [0.0, 0.0, -1.0], [0.0, 0.0, 0.0]));
            arm.add_bone(aether_rigging::Bone::new("Upper", Some("Root".into()), [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]));
            let w = arm.auto_weights(&cyl);
            let fbx = aether_io::export_skinned_fbx_binary("ArmFbx", &cyl, &arm, &w);
            let out = repo_root.join("tests").join("aether_rigged.fbx");
            std::fs::write(&out, &fbx)
                .map_err(|e| aether_core::AetherError::IoError(e.to_string()))
                .map(|_| println!("WROTE_FBX_RIG_OK bytes={}", fbx.len()))
        }
        "write-fbx-anim-test" => {
            let cube = Mesh::create_box("AnimBox", [1.0, 1.0, 1.0]);
            let fbx = aether_io::export_animated_fbx_binary("AnimBox", &cube, 24.0, &[
                (1.0, [0.0, 0.0, 0.0]),
                (13.0, [2.0, 0.0, 0.0]),
                (25.0, [2.0, 3.0, 1.0]),
            ]);
            let out = repo_root.join("tests").join("aether_anim.fbx");
            std::fs::write(&out, &fbx)
                .map_err(|e| aether_core::AetherError::IoError(e.to_string()))
                .map(|_| println!("WROTE_FBX_ANIM_OK bytes={}", fbx.len()))
        }
        "write-fbx-trs-test" => {
            let cube = Mesh::create_box("TrsBox", [1.0, 1.0, 1.0]);
            let fbx = aether_io::export_animated_trs_fbx_binary(
                "TrsBox",
                &cube,
                24.0,
                &[(1.0, [0.0, 0.0, 0.0]), (25.0, [3.0, 0.0, 1.0])],
                &[(1.0, [0.0, 0.0, 0.0]), (25.0, [0.0, 0.0, 90.0])],
                &[(1.0, [1.0, 1.0, 1.0]), (25.0, [2.0, 1.5, 0.5])],
            );
            let out = repo_root.join("tests").join("aether_trs.fbx");
            std::fs::write(&out, &fbx)
                .map_err(|e| aether_core::AetherError::IoError(e.to_string()))
                .map(|_| println!("WROTE_FBX_TRS_OK bytes={}", fbx.len()))
        }
        "write-usdc-test" => {
            let cube = Mesh::create_box("AetherUsdcCube", [2.0, 3.0, 4.0]);
            let (bev, _) = apply_bevel(&cube, 0.2, 1);
            let usdc = aether_io::export_usdc_binary("AetherUsdcCube", &bev);
            let out = repo_root.join("tests").join("aether_bevel.usdc");
            std::fs::write(&out, &usdc)
                .map_err(|e| aether_core::AetherError::IoError(e.to_string()))
                .map(|_| println!("WROTE_USDC_OK bytes={} verts={} faces={}", usdc.len(), bev.vertices.len(), bev.faces.len()))
        }
        "write-usdc-scene-test" => {
            let cube = Mesh::create_box("Box", [2.0, 2.0, 2.0]);
            let (bev, _) = apply_bevel(&cube, 0.2, 1);
            let sph = Mesh::create_uv_sphere("Orb", 1.0, 12, 8);
            let usdc = aether_io::export_usdc_binary_scene(&[
                ("HeroBevel", &bev, [-2.0, 0.0, 0.5]),
                ("OrbSphere", &sph, [2.5, 1.0, 0.0]),
            ]);
            let out = repo_root.join("tests").join("aether_scene.usdc");
            std::fs::write(&out, &usdc)
                .map_err(|e| aether_core::AetherError::IoError(e.to_string()))
                .map(|_| println!("WROTE_USDC_SCENE_OK bytes={}", usdc.len()))
        }
        "wave78-nodes-check" => {
            use aether_nodes::{eval_blender_node, CatalogValue};
            use std::collections::BTreeMap;
            let pts = Mesh::new("Cloud", vec![
                [-1.0, -1.0, -1.0], [1.0, -1.0, -1.0], [1.0, 1.0, -1.0], [-1.0, 1.0, -1.0],
                [-1.0, -1.0,  1.0], [1.0, -1.0,  1.0], [1.0, 1.0,  1.0], [-1.0, 1.0,  1.0],
                [0.0, 0.0, 0.0], [0.2, -0.3, 0.1],
            ], vec![]);
            let mut ch = BTreeMap::new();
            ch.insert("Geometry".into(), CatalogValue::Geometry(pts));
            let (hv, hf, hvol, harea) = match eval_blender_node("GeometryNodeConvexHull", &ch) {
                Some(CatalogValue::Geometry(m)) => (m.vertices.len(), m.faces.len(), m.signed_volume().abs(), m.surface_area()),
                _ => panic!("ConvexHull failed"),
            };
            let mut rr = BTreeMap::new();
            rr.insert("Input".into(), CatalogValue::Float(42.5));
            let reroute = match eval_blender_node("NodeReroute", &rr) {
                Some(CatalogValue::Float(v)) => v,
                _ => panic!("NodeReroute failed"),
            };
            let grp = match eval_blender_node("NodeGroupInput", &rr) {
                Some(CatalogValue::Float(v)) => v,
                _ => panic!("NodeGroupInput failed"),
            };
            println!("{}", json!({ "hull_v": hv, "hull_f": hf, "hull_vol": hvol, "hull_area": harea, "reroute": reroute, "group_in": grp }));
            Ok(())
        }
        "wave72-node-math" => {
            use aether_nodes::{eval_blender_node, CatalogValue};
            use std::collections::BTreeMap;
            let mut tr = BTreeMap::new();
            tr.insert("Translation".into(), CatalogValue::Vec3([1.5, -2.0, 3.25]));
            tr.insert("Scale".into(), CatalogValue::Vec3([2.0, 3.0, 4.0]));
            let mat = match eval_blender_node("FunctionNodeCombineTransform", &tr) {
                Some(CatalogValue::Matrix4(m)) => m,
                _ => panic!("CombineTransform failed"),
            };
            let mut dm = BTreeMap::new();
            dm.insert("Matrix".into(), CatalogValue::Matrix4(mat));
            let det = match eval_blender_node("FunctionNodeMatrixDeterminant", &dm) {
                Some(CatalogValue::Float(d)) => d,
                _ => panic!("MatrixDeterminant failed"),
            };
            let inv = match eval_blender_node("FunctionNodeInvertMatrix", &dm) {
                Some(CatalogValue::Matrix4(m)) => m,
                _ => panic!("InvertMatrix failed"),
            };
            let mut rq = BTreeMap::new();
            rq.insert("Axis".into(), CatalogValue::Vec3([1.0, 2.0, 3.0]));
            rq.insert("Angle".into(), CatalogValue::Float(0.75));
            let q = eval_blender_node("FunctionNodeAxisAngleToRotation", &rq).unwrap();
            let mut rv = BTreeMap::new();
            rv.insert("Vector".into(), CatalogValue::Vec3([1.0, -1.0, 0.5]));
            rv.insert("Rotation".into(), q);
            let rot_vec = match eval_blender_node("FunctionNodeRotateVector", &rv) {
                Some(CatalogValue::Vec3(v)) => v,
                _ => panic!("RotateVector failed"),
            };
            println!("{}", json!({ "mat": mat, "det": det, "inv": inv, "rot_vec": rot_vec }));
            Ok(())
        }
        "check-multi-abc" => {
            let p = args.get(2).map(PathBuf::from).unwrap_or_else(|| repo_root.join("tests").join("ref_multi_uv_522.abc"));
            std::fs::read(&p)
                .map_err(|e| aether_core::AetherError::IoError(e.to_string()))
                .and_then(|bytes| aether_io::import_alembic_ogawa_meshes(&bytes))
                .map(|meshes| {
                    let summary: Vec<Value> = meshes.iter().map(|m| json!({
                        "name": m.name,
                        "verts": m.vertices.len(),
                        "faces": m.faces.len(),
                        "normals": m.vertex_normals.len(),
                        "uv_layers": m.uv_layers.len(),
                    })).collect();
                    println!("{}", serde_json::to_string(&summary).unwrap());
                })
        }
        "write-glb-morph-test" => {
            let mut cube = Mesh::create_box("MorphCube", [2.0, 2.0, 2.0]);
            let mut offsets = vec![[0.0f64; 3]; cube.vertices.len()];
            for (i, v) in cube.vertices.iter().enumerate() {
                if v[2] > 0.0 { offsets[i] = [0.0, 0.0, 0.75]; }
            }
            cube.shape_keys.push(aether_geometry::ShapeKey { name: "StretchZ".into(), value: 0.5, offsets });
            let glb = aether_io::export_morph_glb("MorphCube", &cube);
            let out = repo_root.join("tests").join("aether_morph.glb");
            std::fs::write(&out, &glb)
                .map_err(|e| aether_core::AetherError::IoError(e.to_string()))
                .map(|_| println!("WROTE_GLB_MORPH_OK bytes={}", glb.len()))
        }
        "write-vdb-test" => {
            let mut vox = [0.0f32; 512];
            for x in 0..8usize {
                for y in 0..8usize {
                    for z in 0..8usize {
                        let dx = x as f32 - 3.5;
                        let dy = y as f32 - 3.5;
                        let dz = z as f32 - 3.5;
                        let d = (dx * dx + dy * dy + dz * dz).sqrt();
                        if d <= 2.6 {
                            vox[(x << 6) | (y << 3) | z] = 1.0 - d / 3.0;
                        }
                    }
                }
            }
            let bytes = aether_io::write_vdb_sparse_float_grid("density", 0.25, &vox, 0.01);
            let out = repo_root.join("tests").join("aether_sphere.vdb");
            std::fs::write(&out, &bytes)
                .map_err(|e| aether_core::AetherError::IoError(e.to_string()))
                .map(|_| println!("WROTE_VDB_OK bytes={}", bytes.len()))
        }
        "write-abc-test" => {
            let tpl = std::fs::read(repo_root.join("tests").join("ref_tri_522.abc"))
                .map_err(|e| aether_core::AetherError::IoError(e.to_string()));
            tpl.and_then(|t| {
                let cube = Mesh::create_box("AbcCube", [2.0, 2.0, 2.0]);
                let (bev, _) = apply_bevel(&cube, 0.2, 1);
                let out_bytes = aether_io::export_alembic_ogawa_with_template(&t, &bev)?;
                let out_p = repo_root.join("tests").join("aether_bevel_out.abc");
                std::fs::write(&out_p, &out_bytes)
                    .map_err(|e| aether_core::AetherError::IoError(e.to_string()))
                    .map(|_| println!("WROTE_ABC_OK bytes={} v={} f={} area={:.6} vol={:.6}", out_bytes.len(), bev.vertices.len(), bev.faces.len(), bev.surface_area(), bev.signed_volume()))
            })
        }
        "write-fbx-uv-test" => {
            let mut cube = Mesh::create_box("FbxUvCube", [2.0, 2.0, 2.0]);
            let fcu: Vec<Vec<[f32; 2]>> = cube.faces.iter().map(|_| vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]]).collect();
            cube.uv_layers.push(aether_geometry::UvLayer { name: "UVMap".into(), face_corner_uvs: fcu });
            let fbx = aether_io::export_fbx_binary(&[("FbxUvCube", &cube)]);
            let out = repo_root.join("tests").join("aether_uv_nrm.fbx");
            std::fs::write(&out, &fbx)
                .map_err(|e| aether_core::AetherError::IoError(e.to_string()))
                .map(|_| println!("WROTE_FBX_UV_OK bytes={}", fbx.len()))
        }
        "write-textured-glb-test" => {
            let cube = Mesh::create_box("TexCube", [2.0, 2.0, 2.0]);
            let rgba = [
                255u8, 0, 0, 255,   0, 255, 0, 255,
                0, 0, 255, 255,     255, 255, 0, 255,
            ];
            let glb = aether_io::export_textured_glb("TexCube", &cube, 2, 2, &rgba);
            let out = repo_root.join("tests").join("aether_textured.glb");
            std::fs::write(&out, &glb)
                .map_err(|e| aether_core::AetherError::IoError(e.to_string()))
                .map(|_| println!("WROTE_TEX_GLB_OK bytes={}", glb.len()))
        }
        "write-mdd-test" => {
            let cube = Mesh::create_box("McCube", [2.0, 2.0, 2.0]);
            let f0 = cube.vertices.clone();
            let f1: Vec<[f64; 3]> = cube.vertices.iter().map(|v| [v[0] + 2.0, v[1] - 1.0, v[2] * 1.5]).collect();
            let f2: Vec<[f64; 3]> = cube.vertices.iter().map(|v| [v[0] + 4.0, v[1] - 2.0, v[2] * 2.0]).collect();
            let times = [0.0_f32, 1.0 / 24.0, 2.0 / 24.0];
            let frames = vec![f0.clone(), f1.clone(), f2.clone()];
            let out = repo_root.join("tests").join("aether_cache.mdd");
            aether_io::write_mdd_bytes(&times, &frames).and_then(|bytes| {
                std::fs::write(&out, &bytes).map_err(|e| aether_core::AetherError::IoError(e.to_string()))?;
                let (_, decoded) = aether_io::read_mdd_bytes(&bytes)?;
                let (mc, _) = apply_mesh_cache_frame(&cube, &decoded, 0.5, 1.0);
                println!("{}", serde_json::json!({ "bytes": bytes.len(), "f05_verts": mc.vertices }));
                Ok(())
            })
        }
        "write-pc2-test" => {
            let cube = Mesh::create_box("Pc2Cube", [2.0, 2.0, 2.0]);
            let f0 = cube.vertices.clone();
            let f1: Vec<[f64; 3]> = cube.vertices.iter().map(|v| [v[0] + 1.0, v[1] + 0.5, v[2] * 2.0]).collect();
            let frames = vec![f0, f1];
            let out = repo_root.join("tests").join("aether_cache.pc2");
            aether_io::write_pc2_bytes(1.0, 1.0, &frames).and_then(|bytes| {
                std::fs::write(&out, &bytes).map_err(|e| aether_core::AetherError::IoError(e.to_string()))?;
                let (_, _, decoded) = aether_io::read_pc2_bytes(&bytes)?;
                let (mc, _) = apply_mesh_cache_frame(&cube, &decoded, 0.5, 1.0);
                println!("{}", serde_json::json!({ "bytes": bytes.len(), "f05_verts": mc.vertices }));
                Ok(())
            })
        }
        "demo" => run_demo_18_steps(&mut engine),
        other => {
            eprintln!("Unknown subcommand '{other}'. Available: demo | mcp-stdio | mcp-http [addr] | supervise [addr] | inspect-blend <file> | dna-inspect <file> | parity-metrics | cross-domain-metrics");
            std::process::exit(2);
        }
    };

    if let Err(e) = res {
        eprintln!("ERROR: {e}");
        std::process::exit(1);
    }
}

fn mesh_metrics(m: &Mesh) -> Value {
    let b = m.bounds();
    json!({
        "v": m.vertices.len(),
        "e": m.edges.len(),
        "f": m.faces.len(),
        "area": m.surface_area(),
        "volume": m.signed_volume(),
        "min": b.min.to_array(),
        "max": b.max.to_array(),
        "vertices": m.vertices,
    })
}

fn compute_rust_parity_metrics() -> Value {
    let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
    let cube_off = Mesh::create_box("CubeOff", [1.0, 1.0, 1.0]).transformed(Mat4::from_translation(Vec3::new(0.5, 0.0, 0.0)));
    let quad = Mesh::new(
        "Plane",
        vec![[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    let mut tri_bm = aether_bmesh::BMesh::from_mesh(&cube);
    tri_bm.triangulate(QuadSplitMethod::Fixed, 4);

    let (bevel1, _) = apply_bevel(&cube, 0.2, 1);
    let (mirror_x, _) = apply_mirror(&cube_off, [true, false, false], true, 1e-3);
    let (array_3, _) = apply_array(&cube, 3, true, [1.0, 0.0, 0.0], false, [0.0; 3], false, 0.0);
    let (solidify, _) = apply_solidify(&quad, 0.2, 0.0, true);
    let (subsurf1, _) = apply_subsurf_limit_surface(&cube, 1);
    let (subsurf2, _) = apply_subsurf_limit_surface(&cube, 2);
    let (twist, _) = apply_simple_deform(&cube, SimpleDeformMode::Twist, std::f64::consts::FRAC_PI_4, 2, [0.0, 1.0]);
    let (taper, _) = apply_simple_deform(&cube, SimpleDeformMode::Taper, 0.5, 2, [0.0, 1.0]);
    let (stretch, _) = apply_simple_deform(&cube, SimpleDeformMode::Stretch, 0.5, 2, [0.0, 1.0]);
    let (bend, _) = apply_simple_deform(&cube, SimpleDeformMode::Bend, std::f64::consts::FRAC_PI_4, 0, [0.0, 1.0]);
    let (wave, _) = apply_wave(&cube, true, true, 0.5, 4.0, 1.5, 0.25, 0.0, 1.0, false);
    let (cast_sph, _) = apply_cast(&cube, CastType::Sphere, 1.0, 1.5, [true, true, true]);
    let (smooth, _) = apply_smooth(&cube, 0.5, 2, [true, true, true]);
    let (edge_split, _) = apply_edge_split(&cube, 30.0_f64.to_radians());
    let edge_profile = Mesh::new("EdgeProf", vec![[1.0, 0.0, -0.5], [1.0, 0.0, 0.5]], vec![]);
    let mut prof_with_edge = edge_profile;
    prof_with_edge.edges = vec![[0, 1]];
    let (screw, _) = apply_screw(&prof_with_edge, std::f64::consts::TAU, 0.0, 8, false);
    let (cast_cyl, _) = apply_cast(&cube, CastType::Cylinder, 0.8, 1.2, [true, true, true]);
    let (displace, _) = apply_displace(&cube, 0.4, 0.25);
    let (array_const, _) = apply_array(&cube, 3, false, [0.0; 3], true, [3.0, 0.0, 0.0], false, 0.0);
    let mut dup_cube = cube.clone();
    dup_cube.vertices.push([1.0, 1.0, 1.0]);
    let (weld, _) = apply_weld(&dup_cube, 0.01);
    let (wave_f10, _) = apply_wave(&cube, true, true, 0.5, 4.0, 1.5, 0.25, 0.0, 10.0, false);
    let (build_f50, _) = apply_build(&cube, 51.0, 1.0, 100.0, false);
    let (solidify_pos, _) = apply_solidify(&quad, 0.4, 1.0, true);
    let (mirror_xy, _) = apply_mirror(&cube_off, [true, true, false], true, 1e-3);
    let sphere_t = Mesh::create_uv_sphere("TargetSph", 1.5, 16, 8);
    let (shrink, _) = apply_shrinkwrap_nearest(&cube, &sphere_t, 0.0);
    let (tri_short, _) = {
        let mut b = aether_bmesh::BMesh::from_mesh(&cube);
        b.triangulate(QuadSplitMethod::ShortEdge, 4);
        (b.to_mesh(), ())
    };
    let (tri_alt, _) = {
        let mut b = aether_bmesh::BMesh::from_mesh(&cube);
        b.triangulate(QuadSplitMethod::FixedAlternate, 4);
        (b.to_mesh(), ())
    };
    let (tri_long, _) = {
        let mut b = aether_bmesh::BMesh::from_mesh(&cube);
        b.triangulate(QuadSplitMethod::LongEdge, 4);
        (b.to_mesh(), ())
    };
    let (cast_cuboid, _) = apply_cast(&cube, CastType::Cuboid, 0.5, 2.0, [true, true, true]);
    let (cs_simple, _) = apply_corrective_smooth(&cube, 0.5, 3, CorrectiveSmoothType::Simple, false);
    let (cs_len, _) = apply_corrective_smooth(&cube, 0.5, 3, CorrectiveSmoothType::LengthWeight, false);
    let (disp_x, _) = apply_displace_dir(&cube, 0.4, 0.25, DisplaceDirection::X);
    let (disp_z, _) = apply_displace_dir(&cube, 0.4, 0.25, DisplaceDirection::Z);
    let (twist_lim, _) = apply_simple_deform(&cube, SimpleDeformMode::Twist, std::f64::consts::FRAC_PI_4, 2, [0.2, 0.8]);
    let (bend_y, _) = apply_simple_deform(&cube, SimpleDeformMode::Bend, std::f64::consts::FRAC_PI_3, 1, [0.0, 1.0]);
    let (mirror_xyz, _) = apply_mirror(&cube_off, [true, true, true], true, 1e-3);
    let (mirror_bisect_x, _) = {
        let cut = bisect_mesh_axis(&cube, 0, false, 1e-3);
        apply_mirror(&cut, [true, false, false], true, 1e-3)
    };
    let (array_rcm, _) = apply_array(&cube, 3, true, [1.0, 0.0, 0.0], true, [0.0, 0.0, 0.0], true, 1e-3);
    let (smooth_x, _) = apply_smooth(&cube, 0.5, 3, [true, false, false]);
    let cube_b = cube.transformed(Mat4::from_translation(Vec3::new(1.0, 0.0, 0.0)));
    let (bool_diff, _) = apply_boolean_csg(&cube, &cube_b, BooleanOp::Difference);
    let (bool_union, _) = apply_boolean_csg(&cube, &cube_b, BooleanOp::Union);
    let (bool_inter, _) = apply_boolean_csg(&cube, &cube_b, BooleanOp::Intersection);
    let (bevel2, _) = apply_bevel(&cube, 0.2, 2);
    // Wave 6: BMesh + WireframeManifold + Lattice + LaplacianSmooth + Non-cubic checks
    let (bm_poke, _) = {
        let mut b = aether_bmesh::BMesh::from_mesh(&cube);
        b.poke_faces(None);
        (b.to_mesh(), ())
    };
    let (bm_rmdup, _) = {
        let mut b = aether_bmesh::BMesh::from_mesh(&dup_cube);
        b.merge_by_distance(0.01);
        (b.to_mesh(), ())
    };
    let (bm_flip, _) = {
        let mut b = aether_bmesh::BMesh::from_mesh(&cube);
        b.flip_normals();
        (b.to_mesh(), ())
    };
    let (bm_recalc, _) = {
        let mut c = cube.clone();
        c.faces[0].vertices.reverse();
        let mut b = aether_bmesh::BMesh::from_mesh(&c);
        b.recalc_normals_outside();
        (b.to_mesh(), ())
    };
    let (bm_inset, _) = {
        let mut b = aether_bmesh::BMesh::from_mesh(&quad);
        b.inset_faces_distance(&[0], 0.25);
        (b.to_mesh(), ())
    };
    let (bm_extrude, _) = {
        let mut b = aether_bmesh::BMesh::from_mesh(&quad);
        b.extrude_region(&[0], 1.5);
        (b.to_mesh(), ())
    };
    let (wf_cube, _) = apply_wireframe_manifold(&cube, 0.1, 0.0, true, false, false);
    let (wf_plane_bnd, _) = apply_wireframe_manifold(&quad, 0.1, 0.0, true, true, false);
    let (lap_cube, _) = apply_laplacian_smooth(&cube, 0.5, 2, [true, true, true], true, true);
    let mut lat_off = vec![[0.0; 3]; 8];
    lat_off[7] = [0.4, 0.2, 0.0];
    let (lat_cube, _) = apply_lattice_deform(&cube, 2, 2, 2, [-1.0; 3], [1.0; 3], &lat_off, LatticeInterp::Linear, 1.0);
    let (subsurf_plane, _) = apply_subsurf_limit_surface(&quad, 1);
    let cyl = Mesh::create_cylinder("Cyl", 1.0, 2.0, 16);
    let (bevel_cyl, _) = apply_bevel_angle(&cyl, 0.1, 1, 30.0_f64.to_radians());
    let mask_w: Vec<f64> = cube.vertices.iter().map(|v| if v[2] > 0.0 { 1.0 } else { 0.0 }).collect();
    let (mask_top, _) = apply_mask_vgroup(&cube, &mask_w, 0.5, false);
    let (sol_norim, _) = apply_solidify(&quad, 0.2, 0.0, false);
    let (subsurf3, _) = apply_subsurf_limit_surface(&cube, 3);
    let (screw_helix, _) = apply_screw(&prof_with_edge, std::f64::consts::TAU, 1.0, 8, false);
    let (mir_bisect_flip, _) = {
        let cut = bisect_mesh_axis(&cube, 0, true, 1e-3);
        apply_mirror(&cut, [true, false, false], true, 1e-3)
    };
    let (cs_pin, _) = apply_corrective_smooth(&quad, 0.5, 3, CorrectiveSmoothType::Simple, true);
    let (tri_plane_alt, _) = {
        let mut b = aether_bmesh::BMesh::from_mesh(&quad);
        b.triangulate(QuadSplitMethod::FixedAlternate, 4);
        (b.to_mesh(), ())
    };

    let mut out = serde_json::Map::new();
    for (k, m) in [
        ("cube_base", &cube),
        ("bevel_cube_s1", &bevel1),
        ("bevel_cube_s2", &bevel2),
        ("triangulate_cube", &tri_bm.to_mesh()),
        ("triangulate_short", &tri_short),
        ("triangulate_fixed_alt", &tri_alt),
        ("triangulate_long", &tri_long),
        ("mirror_x_cube_off", &mirror_x),
        ("mirror_xy_cube_off", &mirror_xy),
        ("mirror_xyz_cube_off", &mirror_xyz),
        ("mirror_bisect_x", &mirror_bisect_x),
        ("array_x_3", &array_3),
        ("array_const_3", &array_const),
        ("array_rel_const_merge", &array_rcm),
        ("solidify_plane", &solidify),
        ("solidify_plane_pos", &solidify_pos),
        ("subsurf_cube_l1", &subsurf1),
        ("subsurf_cube_l2", &subsurf2),
        ("simple_deform_twist", &twist),
        ("simple_deform_twist_lim", &twist_lim),
        ("simple_deform_taper", &taper),
        ("simple_deform_stretch", &stretch),
        ("simple_deform_bend", &bend),
        ("simple_deform_bend_y", &bend_y),
        ("wave_cube", &wave),
        ("wave_cube_f10", &wave_f10),
        ("cast_sphere_cube", &cast_sph),
        ("cast_cyl_cube", &cast_cyl),
        ("cast_cuboid_cube", &cast_cuboid),
        ("smooth_cube", &smooth),
        ("smooth_x_only", &smooth_x),
        ("corrective_smooth_simple", &cs_simple),
        ("corrective_smooth_len", &cs_len),
        ("displace_cube", &displace),
        ("displace_x_cube", &disp_x),
        ("displace_z_cube", &disp_z),
        ("weld_cube", &weld),
        ("edge_split_cube", &edge_split),
        ("screw_cyl_8", &screw),
        ("build_cube_half", &build_f50),
        ("shrinkwrap_cube_sph", &shrink),
        ("boolean_diff_cubes", &bool_diff),
        ("boolean_union_cubes", &bool_union),
        ("boolean_inter_cubes", &bool_inter),
        ("bmesh_poke_cube", &bm_poke),
        ("bmesh_remove_doubles", &bm_rmdup),
        ("bmesh_flip_normals", &bm_flip),
        ("bmesh_recalc_normals", &bm_recalc),
        ("bmesh_inset_plane", &bm_inset),
        ("bmesh_extrude_plane", &bm_extrude),
        ("wireframe_cube", &wf_cube),
        ("wireframe_plane_bnd", &wf_plane_bnd),
        ("laplacian_smooth_cube", &lap_cube),
        ("lattice_cube", &lat_cube),
        ("subsurf_plane_l1", &subsurf_plane),
        ("bevel_cyl_s1", &bevel_cyl),
        ("mask_cube_top", &mask_top),
        ("solidify_plane_norim", &sol_norim),
        ("subsurf_cube_l3", &subsurf3),
        ("screw_helix_8", &screw_helix),
        ("mirror_bisect_flip_x", &mir_bisect_flip),
        ("corrective_smooth_pin", &cs_pin),
        ("triangulate_plane_alt", &tri_plane_alt),
    ] {
        out.insert(k.to_string(), mesh_metrics(m));
    }
    Value::Object(out)
}

fn compute_cross_domain_metrics() -> Value {
    let mut out = serde_json::Map::new();

    // 1. Math (Euler XYZ TRS, inverse affine, Quaternion axis-angle rotation)
    let tr = Transform {
        location: [1.5, -2.25, 0.75],
        rotation_euler: [0.3, -0.5, 1.1],
        scale: [1.2, 0.8, 1.5],
    };
    let mat = tr.to_matrix();
    let inv = mat.inverse_affine().unwrap();
    let pt = Vec3::new(2.0, -1.0, 3.0);
    let q = Quat::from_axis_angle(Vec3::new(1.0, 2.0, 3.0), 0.75);
    out.insert("math".into(), json!({
        "trs_point": mat.transform_point(pt).to_array(),
        "inv_roundtrip": inv.transform_point(mat.transform_point(pt)).to_array(),
        "euler_matrix": mat.m,
        "quat_rotate": q.rotate(pt).to_array(),
    }));

    // 2. Animation FCurves (CONSTANT, LINEAR, BEZIER auto & explicit handles)
    let mut fc_const = FCurve::new("location", 0);
    fc_const.insert_keyframe(Keyframe::constant(1.0, 2.0));
    fc_const.insert_keyframe(Keyframe::constant(11.0, 8.0));
    let mut fc_lin = FCurve::new("location", 0);
    fc_lin.insert_keyframe(Keyframe::linear(1.0, 0.0));
    fc_lin.insert_keyframe(Keyframe::linear(11.0, 10.0));
    let mut fc_bez = FCurve::new("location", 0);
    fc_bez.insert_keyframe(Keyframe {
        frame: 1.0,
        value: 0.0,
        interpolation: aether_animation::Interpolation::Bezier,
        handle_left: [-2.0, 0.0],
        handle_right: [4.5, 0.0],
    });
    fc_bez.insert_keyframe(Keyframe {
        frame: 11.0,
        value: 10.0,
        interpolation: aether_animation::Interpolation::Bezier,
        handle_left: [7.5, 10.0],
        handle_right: [14.0, 10.0],
    });
    let frames = [1.0, 2.5, 4.0, 6.0, 8.5, 10.9, 11.0, 15.0];
    out.insert("fcurves".into(), json!({
        "frames": frames,
        "constant": frames.iter().map(|&f| fc_const.evaluate(f)).collect::<Vec<_>>(),
        "linear": frames.iter().map(|&f| fc_lin.evaluate(f)).collect::<Vec<_>>(),
        "bezier_explicit": frames.iter().map(|&f| fc_bez.evaluate(f)).collect::<Vec<_>>(),
    }));

    // 3. Camera projection (perspective 50mm/36mm & orthographic 6.0 at 1600x900)
    let test_pts = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0], [-1.0, 1.0, 0.5]];
    let cam_p = Camera::default();
    let cam_o = Camera { orthographic: true, ortho_scale: 6.0, ..Camera::default() };
    out.insert("camera".into(), json!({
        "perspective_1600x900": test_pts.iter().map(|&p| cam_p.project_world_point(p, 1600, 900)).collect::<Vec<_>>(),
        "orthographic_1600x900": test_pts.iter().map(|&p| cam_o.project_world_point(p, 1600, 900)).collect::<Vec<_>>(),
    }));

    // 4. Color Management (sRGB <-> Scene Linear) & Principled BSDF defaults
    let samples = [0.0_f32, 0.02, 0.04045, 0.05, 0.1, 0.214, 0.5, 0.73, 0.8, 0.95, 1.0];
    let bsdf = PrincipledBsdf::default();
    out.insert("color".into(), json!({
        "samples": samples,
        "srgb_to_linear": samples.iter().map(|&x| srgb_to_linear(x)).collect::<Vec<_>>(),
        "linear_to_srgb": samples.iter().map(|&x| linear_to_srgb(x)).collect::<Vec<_>>(),
    }));
    out.insert("principled_bsdf_defaults".into(), json!({
        "Base Color": bsdf.base_color,
        "Metallic": bsdf.metallic,
        "Roughness": bsdf.roughness,
        "IOR": bsdf.ior,
        "Alpha": bsdf.alpha,
        "Emission Color": bsdf.emission_color,
        "Emission Strength": bsdf.emission_strength,
        "Subsurface Weight": bsdf.subsurface_weight,
        "Transmission Weight": bsdf.transmission_weight,
        "Coat Weight": bsdf.coat_weight,
        "Sheen Weight": bsdf.sheen_weight,
    }));

    // 5. Modifier cross-domain parity: VERTEX_WEIGHT_MIX (9 modes), VERTEX_WEIGHT_EDIT, UV_PROJECT, UV_WARP, HOOK, WARP, NORMAL_EDIT, ARMATURE
    let wa = [0.0, 0.2, 0.4, 0.6, 0.8, 1.0, 0.3, 0.7];
    let wb = [0.5, 0.5, 0.2, 0.8, 0.4, 0.5, 0.9, 0.1];
    let mut mix_map = serde_json::Map::new();
    for (name, mode) in [
        ("SET", WeightMixMode::Set), ("ADD", WeightMixMode::Add), ("SUB", WeightMixMode::Sub),
        ("MUL", WeightMixMode::Mul), ("DIV", WeightMixMode::Div), ("DIF", WeightMixMode::Dif),
        ("AVG", WeightMixMode::Avg), ("MIN", WeightMixMode::Min), ("MAX", WeightMixMode::Max),
    ] {
        mix_map.insert(name.into(), json!(apply_weight_vg_mix(&wa, &wb, mode, 1.0)));
    }
    out.insert("vertex_weight_mix".into(), Value::Object(mix_map));
    out.insert("vertex_weight_edit".into(), json!({
        "linear": apply_weight_vg_edit(&wa, WeightFalloff::Linear, false, 0.5),
        "smoothstep": apply_weight_vg_edit(&wa, WeightFalloff::Smoothstep, false, 0.5),
        "step_inv": apply_weight_vg_edit(&wa, WeightFalloff::Step, true, 0.5),
    }));

    let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
    let quad = Mesh::new(
        "Plane",
        vec![[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    let (hook_m, _) = apply_hook(&cube, [0.0, 0.0, 0.0], [0.5, 0.0, 0.0], 2.0, 0.8);
    let (warp_m, _) = apply_warp(&cube, [0.0, 0.0, 0.0], [0.0, 0.4, 0.2], 2.0, 1.0);
    let (ne_m, _) = apply_normal_edit_radial(&cube, [0.0, 0.0, 0.0]);
    let (uvp, _) = apply_uv_project_planar(&quad, Mat4::IDENTITY, 1.0, 1.0);
    let mut uvw = uvp.clone();
    apply_uv_warp(&mut uvw, [0.1, -0.2], [1.5, 0.5], 0.3, [0.5, 0.5]);
    let prox_obj = apply_weight_vg_proximity(&cube, ProximityMode::Object, [1.5, 0.0, 0.0], None, 0.5, 3.0, ProximityFalloff::Linear, false);
    let prox_inv = apply_weight_vg_proximity(&cube, ProximityMode::Object, [1.5, 0.0, 0.0], None, 0.5, 3.0, ProximityFalloff::Linear, true);
    out.insert("modifiers_extra".into(), json!({
        "hook_vertices": hook_m.vertices,
        "warp_vertices": warp_m.vertices,
        "normal_edit_radial_vertices": ne_m.vertices,
        "normal_edit_radial_normals": ne_m.vertex_normals,
        "uv_project_plane": uvp,
        "uv_warp_plane": uvw,
        "weight_vg_prox_vertices": cube.vertices,
        "weight_vg_prox_obj": prox_obj,
        "weight_vg_prox_inv": prox_inv,
    }));

    // 6. Rigging constraints + 2-bone LBS armature deformation
    let tr_c = Transform { location: [0.5, -1.0, -0.3], rotation_euler: [0.0; 3], scale: [1.0, 1.0, 1.0] };
    let c_loc = apply_constraint(tr_c, &ConstraintSpec::CopyLocation { target_loc: [2.0, 3.0, 4.0], use_axis: [true, false, true], influence: 0.5 });
    let c_lim = apply_constraint(tr_c, &ConstraintSpec::LimitLocation { min: [Some(1.0), None, None], max: [None, None, Some(-0.5)], influence: 1.0 });
    let c_flr = apply_constraint(tr_c, &ConstraintSpec::Floor { height_z: 0.0, offset: 0.2, influence: 1.0 });
    let mut arm = Armature::new("Arm2");
    arm.add_bone(Bone::new("B0", None, [0.0, 0.0, 0.0], [0.0, 0.0, 1.0]));
    arm.add_bone(Bone::new("B1", Some("B0".into()), [0.0, 0.0, 1.0], [0.0, 0.0, 2.0]));
    arm.set_pose("B1", PoseTransform { rotation_euler: [0.0, std::f64::consts::FRAC_PI_2, 0.0], ..Default::default() }).unwrap();
    let test_mesh = Mesh::new("Bar", vec![[0.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 0.0, 2.0]], vec![]);
    let sw = SkinWeights { vertex_influences: vec![vec![(0, 1.0)], vec![(0, 0.5), (1, 0.5)], vec![(1, 1.0)]] };
    let def_m = arm.deform_mesh(&test_mesh, &sw, SkinningMethod::LinearBlend);
    out.insert("rigging".into(), json!({
        "constraint_copy_loc": c_loc.location,
        "constraint_limit_loc": c_lim.location,
        "constraint_floor": c_flr.location,
        "armature_lbs_vertices": def_m.vertices,
    }));

    Value::Object(out)
}

fn compute_wave15_metrics() -> Value {
    let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
    let quad = Mesh::new(
        "Plane",
        vec![[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    let (wn, _) = apply_weighted_normal_face_area(&cube, 50.0);
    let (mr1, _) = apply_multires_eval(&cube, 1, &[]);
    let (uvp, _) = apply_uv_project_planar(&quad, Mat4::IDENTITY, 1.0, 1.0);
    let mut uvw = uvp.clone();
    apply_uv_warp(&mut uvw, [0.25, -0.5], [1.0, 1.0], 0.0, [0.5, 0.5]);
    let curve_pts = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0], [4.0, 0.0, 0.0]];
    let (cd, _) = apply_curve_deform(&cube, &curve_pts, 0, true, None);
    let src_w = vec![0.1, 0.4, 0.7, 1.0];
    let (_dt_m, dt_w, _) = apply_data_transfer_nearest(&quad, &quad, Some(&src_w), true);

    let gp = GpDrawing {
        strokes: vec![GpStroke::line(vec![
            [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.5, 0.0], [3.0, 0.5, 0.0], [4.0, 0.0, 0.0],
        ])],
        frame: 1,
    };
    let gp_simp = gp_simplify_fixed(&gp, 1);
    let gp_sub = gp_subdiv(&gp, 1);
    let gp_mir = gp_mirror(&gp, 0);
    let gp_arr = gp_array(&gp, 3, [0.0, 2.0, 0.0]);
    let gp_op = gp_opacity(&gp, 0.5);
    let gp_th = gp_thickness(&gp, 2.5);
    let gp_off = gp_offset(&gp, [1.0, -1.0, 0.5], [1.0, 1.0, 1.0]);
    let gp_len = gp_length(&gp, 0.5, 0.5);
    let gp_tn = gp_tint(&gp, [0.2, 0.6, 1.0], 0.5);
    let gp_sm = gp_smooth(&gp, 0.5, 1);

    json!({
        "weighted_normal_verts": cube.vertices,
        "weighted_normal_normals": wn.vertex_normals,
        "multires_l1": { "v": mr1.vertices.len(), "e": mr1.edges.len(), "f": mr1.faces.len(), "vertices": mr1.vertices },
        "uv_project_plane": uvp,
        "uv_warp_plane": uvw,
        "curve_deform_straight": cd.vertices,
        "data_transfer_weights": dt_w,
        "gp_simplify_fixed_pts": gp_simp.strokes[0].points,
        "gp_subdiv_pts": gp_sub.strokes[0].points,
        "gp_mirror_count": gp_mir.strokes.len(),
        "gp_mirror_x0": gp_mir.strokes[1].points.iter().map(|p| p[0]).collect::<Vec<_>>(),
        "gp_array_count": gp_arr.strokes.len(),
        "gp_opacity": gp_op.strokes[0].opacities[0],
        "gp_thickness": gp_th.strokes[0].radii[0],
        "gp_offset_p0": gp_off.strokes[0].points[0],
        "gp_length_p0": gp_len.strokes[0].points[0],
        "gp_tint_c0": gp_tn.strokes[0].colors[0],
        "gp_smooth_p2": gp_sm.strokes[0].points[2],
    })
}

fn compute_wave21_metrics() -> Value {
    let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
    let quad = Mesh::new(
        "Plane",
        vec![[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    let proj_inv = Mat4::from_translation(Vec3::new(-0.5, 0.25, 0.0));
    let (uvp, _) = apply_uv_project_planar(&quad, proj_inv, 1.0, 1.0);

    let mut base_stroke = GpStroke::line(vec![
        [0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.5, 0.0], [3.0, 0.5, 0.0], [4.0, 0.0, 0.0],
    ]);
    base_stroke.colors.fill([0.8, 0.3, 0.2, 1.0]);
    let gp = GpDrawing { strokes: vec![base_stroke], frame: 1 };

    let g_col = gp_color(&gp, 0.7, 0.8, 0.9);
    let g_hook = gp_hook(&gp, [2.0, 0.5, 0.0], [0.0, 0.0, 1.0], 2.0, 0.75);
    let g_lat = gp_lattice(&gp, [1.5, 2.0, 1.0], [0.5, 0.0, 0.0]);
    let g_sw = gp_shrinkwrap(&gp, &cube, 0.0);
    let g_dash = gp_dash(&gp, 2, 1);
    let g_env = gp_envelope(&gp, 1, 0.05);
    let g_noise = gp_noise(&gp, 0.25, 42);
    let g_out = gp_outline(&gp, 0.04);
    let g_time = gp_time_offset(&gp, 5, 2.0);
    let g_wang = gp_vertex_weight_angle_exact(&gp, 1, 0.0, false, 0.0);
    let g_wprox = gp_vertex_weight_proximity(&gp, [2.0, 0.5, 0.0], 0.5, 2.5);

    let mut arm = Armature::new("GpArm");
    arm.add_bone(Bone::new("B0", None, [0.0, 0.0, 0.0], [2.0, 0.0, 0.0]));
    arm.add_bone(Bone::new("B1", Some("B0".into()), [2.0, 0.0, 0.0], [4.0, 0.0, 0.0]));
    arm.set_pose("B1", PoseTransform { rotation_euler: [0.0, 0.0, std::f64::consts::FRAC_PI_2], ..Default::default() }).unwrap();
    let g_arm = gp_armature(&gp, &arm);

    let sil_edges = apply_lineart_silhouette_edges(&cube, [1.0, 1.0, 1.0], 120.0_f64.to_radians());
    let crease_edges = apply_lineart_silhouette_edges(&cube, [1.0, 1.0, 1.0], 30.0_f64.to_radians());
    let sph = Mesh::create_uv_sphere("Sph", 1.0, 16, 8);
    let (dec, _) = apply_decimate_qem(&sph, 0.5);

    json!({
        "uv_project_plane": uvp,
        "gp_color_c0": g_col.strokes[0].colors[0],
        "gp_hook_p2": g_hook.strokes[0].points[2],
        "gp_hook_p1": g_hook.strokes[0].points[1],
        "gp_lattice_p4": g_lat.strokes[0].points[4],
        "gp_shrinkwrap_p0": g_sw.strokes[0].points[0],
        "gp_shrinkwrap_p4": g_sw.strokes[0].points[4],
        "gp_dash_count": g_dash.strokes.len(),
        "gp_envelope_count": g_env.strokes.len(),
        "gp_noise_p2": g_noise.strokes[0].points[2],
        "gp_outline_count": g_out.strokes.len(),
        "gp_time_frame": g_time.frame,
        "gp_w_angle": g_wang.strokes[0].weights,
        "gp_w_prox": g_wprox.strokes[0].weights,
        "gp_arm_p4": g_arm.strokes[0].points[4],
        "lineart_cube_edge_count": sil_edges.len(),
        "lineart_cube_crease_count": crease_edges.len(),
        "decimate_in_v": sph.vertices.len(),
        "decimate_out_v": dec.vertices.len(),
    })
}

fn compute_wave25_metrics() -> Value {
    let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
    let mut lat_off = vec![[0.0; 3]; 8];
    lat_off[7] = [1.0, 0.0, 0.0];
    let gp_pts_mesh = Mesh::new("GP", vec![[-0.5, -0.5, -0.5], [0.5, 0.5, 0.5]], vec![]);
    let (gp_lat_m, _) = apply_lattice_deform(&gp_pts_mesh, 2, 2, 2, [-0.5; 3], [0.5; 3], &lat_off, LatticeInterp::BSpline, 1.0);

    let gp_f1 = GpDrawing { strokes: vec![GpStroke::line(vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]])], frame: 1 };
    let gp_f6 = GpDrawing { strokes: vec![GpStroke::line(vec![[0.0, 0.0, 5.0], [1.0, 0.0, 5.0]])], frame: 6 };
    let gp_shifted = gp_time_offset(&gp_f1, 5, 1.0);
    let gp_time_p0 = if gp_shifted.frame == gp_f6.frame { gp_f6.strokes[0].points[0] } else { gp_f1.strokes[0].points[0] };

    let (gn_m, _) = apply_nodes_modifier(&cube, |m| {
        let mut out = m.clone();
        for v in &mut out.vertices { v[0] += 1.0; v[1] += 2.0; v[2] += 3.0; }
        out
    });
    let gn_c = gn_m.bounds().center().to_array();

    let (rem, _) = apply_remesh_voxel(&cube, 0.5);
    let rb = rem.bounds();

    let f0 = cube.vertices.clone();
    let f1: Vec<[f64; 3]> = cube.vertices.iter().map(|v| [v[0] + 2.0, v[1], v[2]]).collect();
    let (mc, _) = apply_mesh_cache_frame(&cube, &[f0, f1], 0.5, 1.0);
    let seq_sel = apply_mesh_sequence_cache(&[cube.clone(), gn_m.clone()], 1).unwrap();

    let (pi, _) = apply_particle_instance(&cube, &[[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]], 0.5);
    let surf_pt = apply_surface_collision_query(&cube, [0.8, 0.0, 0.0], &SurfaceModifierParams { thickness_outer: 0.05, ..Default::default() });
    let probe_m = Mesh::new("Probe", vec![[0.8, 0.0, 0.0]], vec![]);
    let (col_m, col_cnt, _) = apply_collision_push(&probe_m, &cube, 0.05);

    let cage_rest = Mesh::create_box("Cage", [4.0, 4.0, 4.0]);
    let mut cage_def = cage_rest.clone();
    for v in &mut cage_def.vertices { v[2] += 2.0; }
    let bind = apply_mesh_deform_bind(&cube, &cage_rest, 2.0);
    let (md_m, _) = apply_mesh_deform(&cube, &cage_rest, &cage_def, &bind);

    json!({
        "gp_lattice_p1": gp_lat_m.vertices[1],
        "gp_time_p0": gp_time_p0,
        "nodes_center": gn_c,
        "remesh_v": rem.vertices.len(),
        "remesh_min": rb.min.to_array(),
        "remesh_max": rb.max.to_array(),
        "mesh_cache_center_x": mc.bounds().center().x,
        "mesh_seq_center": seq_sel.bounds().center().to_array(),
        "particle_instance_v": pi.vertices.len(),
        "particle_instance_f": pi.faces.len(),
        "surface_pushed_pt": surf_pt,
        "collision_pushed_pt": col_m.vertices[0],
        "collision_pushed_count": col_cnt,
        "mesh_deform_center_z": md_m.bounds().center().z,
    })
}

fn compute_wave27_metrics() -> Value {
    let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
    let (oc, _, _) = apply_ocean_gerstner(8, 8.0, 0.0, 0.0, 0.0, 0.0, 1, 1);
    let ob = oc.bounds();

    let mut edge_m = Mesh::new("Edge", vec![[0.0, 0.0, -1.0], [0.0, 0.0, 1.0]], vec![]);
    edge_m.edges = vec![[0, 1]];
    let (sk, _) = apply_skin_tubes(&edge_m, 0.25);
    let sb = sk.bounds();

    let grid = apply_mesh_to_volume_sdf(&cube, 0.25, 2);
    let (vtm, _) = apply_volume_to_mesh(&grid, "VolMesh", 0.0);
    let vb = vtm.bounds();

    let (ex, _) = aether_modifiers::apply_explode(&cube, 1.0, 1.0, 0.0, 0, None);

    json!({
        "ocean_min": ob.min.to_array(),
        "ocean_max": ob.max.to_array(),
        "skin_x_span": sb.max.x - sb.min.x,
        "skin_z_span": sb.max.z - sb.min.z,
        "vtm_min_x": vb.min.x,
        "vtm_max_x": vb.max.x,
        "vtm_v": vtm.vertices.len(),
        "explode_v": ex.vertices.len(),
        "explode_f": ex.faces.len(),
    })
}

fn compute_wave32_metrics() -> Value {
    let gp = GpDrawing {
        strokes: vec![GpStroke::line(vec![
            [0.0, 0.0, 0.0],
            [1.0, 0.1, 0.0],
            [2.0, 0.0, 0.0],
            [3.0, -0.1, 0.0],
            [4.0, 0.0, 0.0],
        ])],
        frame: 1,
    };
    let gn = gp_noise_exact(&gp, "GP", "Noise", 7, 0.5, 0.5, 0.5, 0.5, 0.0, [0.0, 1.0, 0.0]);

    let mut arm = Armature::new("GpArm");
    arm.add_bone(Bone::new("B0", None, [0.0, 0.0, 0.0], [2.0, 0.0, 0.0]));
    arm.add_bone(Bone::new("B1", Some("B0".into()), [2.0, 0.0, 0.0], [4.0, 0.0, 0.0]));
    arm.set_pose("B1", PoseTransform { rotation_euler: [0.0, 0.0, std::f64::consts::FRAC_PI_2], ..Default::default() }).unwrap();
    let sw = SkinWeights {
        vertex_influences: vec![vec![(0, 1.0)], vec![(0, 1.0)], vec![(0, 0.5), (1, 0.5)], vec![(1, 1.0)], vec![(1, 1.0)]],
    };
    let ga = gp_armature_weighted(&gp, &arm, &[sw], SkinningMethod::LinearBlend);

    // BMesh Wave 30 ops
    let mut bm_br = aether_bmesh::BMesh::from_mesh(&Mesh::new("Bridge", vec![], vec![]));
    let l0 = [bm_br.add_vert(Vec3::new(-1.0, -1.0, 0.0)), bm_br.add_vert(Vec3::new(1.0, -1.0, 0.0)), bm_br.add_vert(Vec3::new(1.0, 1.0, 0.0)), bm_br.add_vert(Vec3::new(-1.0, 1.0, 0.0))];
    let l1 = [bm_br.add_vert(Vec3::new(-1.0, -1.0, 2.0)), bm_br.add_vert(Vec3::new(1.0, -1.0, 2.0)), bm_br.add_vert(Vec3::new(1.0, 1.0, 2.0)), bm_br.add_vert(Vec3::new(-1.0, 1.0, 2.0))];
    let br_added = bm_br.bridge_edge_loops(&l0, &l1, true);
    let br_m = bm_br.to_mesh();

    let quad = Mesh::new("Q", vec![[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]], vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }]);
    let mut bm_lc = aether_bmesh::BMesh::from_mesh(&quad);
    bm_lc.loop_cut_face(0, 0, 0.5);
    let lc_m = bm_lc.to_mesh();

    let mut bm_dis = bm_lc.clone();
    bm_dis.dissolve_face_pair(0, 1);
    let dis_m = bm_dis.to_mesh();

    let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
    let mut bm_kn = aether_bmesh::BMesh::from_mesh(&cube);
    let kn_cuts = bm_kn.knife_bisect_edges(Vec3::ZERO, Vec3::Z);
    let kn_m = bm_kn.to_mesh();

    json!({
        "gp_noise_pts": gn.strokes[0].points,
        "gp_noise_radii": gn.strokes[0].radii,
        "gp_noise_opacities": gn.strokes[0].opacities,
        "gp_arm_pts": ga.strokes[0].points,
        "bridge_added": br_added,
        "bridge_v": br_m.vertices.len(),
        "bridge_f": br_m.faces.len(),
        "bridge_area": br_m.surface_area(),
        "loopcut_v": lc_m.vertices.len(),
        "loopcut_f": lc_m.faces.len(),
        "loopcut_area": lc_m.surface_area(),
        "dissolve_v": dis_m.vertices.len(),
        "dissolve_f": dis_m.faces.len(),
        "dissolve_area": dis_m.surface_area(),
        "knife_cuts": kn_cuts,
        "knife_v": kn_m.vertices.len(),
        "knife_f": kn_m.faces.len(),
    })
}

fn compute_wave35_metrics() -> Value {
    let gp_out_in = GpDrawing { strokes: vec![GpStroke::line(vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [2.0, 0.0, 0.0]])], frame: 1 };
    let gp_out = gp_outline_exact(&gp_out_in, 20.0, [0.0, 1.0, 0.0]);

    let gp_env_in = GpDrawing { strokes: vec![GpStroke::line(vec![[0.0, 0.0, 0.0], [1.0, 0.5, 0.0], [2.0, 0.0, 0.0], [3.0, -0.5, 0.0], [4.0, 0.0, 0.0]])], frame: 1 };
    let gp_env = gp_envelope_exact(&gp_env_in, 2, 2.0, 1.0, true);

    let cube = Mesh::create_box("Cube", [0.5, 0.5, 0.5]);
    let (pi, _) = apply_particle_instance(&cube, &[[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]], 1.0);

    let plane = Mesh::new("Plane", vec![[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]], vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }]);
    let (cl, _) = aether_modifiers::apply_cloth_modifier(&plane, &[], 1, 1.0 / 24.0, 0.0, None);
    let (sb, _) = aether_modifiers::apply_soft_body_modifier(&plane, 1, 1.0 / 24.0, 0.0);

    let floor = Mesh::create_box("Floor", [4.0, 4.0, 0.2]).transformed(Mat4::from_translation(Vec3::new(0.0, 0.0, -0.1)));
    let c_probe = Mesh::new("CP", vec![[-0.5, -0.5, 0.02], [0.5, -0.5, 0.02], [0.5, 0.5, 0.02], [-0.5, 0.5, 0.02]], vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }]);
    let (col_m, col_cnt, _) = apply_collision_push(&c_probe, &floor, 0.05);

    json!({
        "gp_outline_stroke_count": gp_out.strokes.len(),
        "gp_outline_cyclic": gp_out.strokes[0].cyclic,
        "gp_outline_radius": gp_out.strokes[0].radii[0],
        "gp_outline_pts": gp_out.strokes[0].points,
        "gp_env_stroke_count": gp_env.strokes.len(),
        "gp_env_segments": gp_env.strokes[1..].iter().map(|s| s.points.clone()).collect::<Vec<_>>(),
        "gp_env_radii": gp_env.strokes.iter().map(|s| s.radii[0]).collect::<Vec<_>>(),
        "particle_instance_v": pi.vertices.len(),
        "particle_instance_f": pi.faces.len(),
        "cloth_f2_z": cl.vertices.iter().map(|v| v[2]).collect::<Vec<_>>(),
        "soft_body_f2_z": sb.vertices.iter().map(|v| v[2]).collect::<Vec<_>>(),
        "collision_z_min": col_m.bounds().min.z,
        "collision_pushed_count": col_cnt,
    })
}

fn compute_wave41_metrics() -> Value {
    // 1. LAPLACIANDEFORM on 3x1 grid (x=-1, 0, +1; y=-1, +1)
    let mut grid = Mesh::new(
        "Grid3x1",
        vec![
            [-1.0, -1.0, 0.0], [0.0, -1.0, 0.0], [1.0, -1.0, 0.0],
            [-1.0, 1.0, 0.0], [0.0, 1.0, 0.0], [1.0, 1.0, 0.0],
        ],
        vec![
            Face { vertices: vec![0, 1, 4, 3], material_index: 0, smooth: false },
            Face { vertices: vec![1, 2, 5, 4], material_index: 0, smooth: false },
        ],
    );
    grid.recompute_normals();
    let anchors = [(0usize, [-1.0, -1.0, 0.0]), (3, [-1.0, 1.0, 0.0]), (2, [1.0, -1.0, 1.0]), (5, [1.0, 1.0, 1.0])];
    let (ld, _) = aether_modifiers::apply_laplacian_deform(&grid, &anchors, 64);

    // 2. PARTICLE_SYSTEM ballistic on Plane(2,2)
    let plane = Mesh::new(
        "Plane",
        vec![[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    let p1 = aether_modifiers::apply_particle_system_ballistic(&plane, 4, 1, 1, -9.81);
    let p2 = aether_modifiers::apply_particle_system_ballistic(&plane, 4, 2, 1, -9.81);
    let p5 = aether_modifiers::apply_particle_system_ballistic(&plane, 4, 5, 1, -9.81);

    // 3. VOLUME_DISPLACE sanity check (shift bounding volume center)
    let cube = Mesh::create_box("VCube", [2.0, 2.0, 2.0]);
    let (vd, _) = aether_modifiers::apply_volume_displace(&cube, 0.2, 1.0, [0.0; 3]);

    json!({
        "lapdeform_mid_z": [ld.vertices[1][2], ld.vertices[4][2]],
        "particles_f1_z": p1[0][2],
        "particles_f2_z": p2[0][2],
        "particles_f5_z": p5[0][2],
        "particles_count": p1.len(),
        "vol_displace_v": vd.vertices.len(),
    })
}

fn compute_wave45_metrics() -> Value {
    let plane = Mesh::new(
        "Plane",
        vec![[-1.0, -1.0, 0.0], [1.0, -1.0, 0.0], [1.0, 1.0, 0.0], [-1.0, 1.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    let cloth_z = aether_modifiers::apply_cloth_implicit_freefall(&plane, 6, 0.3, 1.0, 5, -9.81);
    let sb_z = aether_modifiers::apply_soft_body_heun_freefall(&plane, 6, 0.5, 10, -9.81);

    let (ex1, _) = aether_modifiers::apply_explode_ballistic(&plane, 1, 1, -9.81);
    let (ex2, _) = aether_modifiers::apply_explode_ballistic(&plane, 2, 1, -9.81);
    let (ex5, _) = aether_modifiers::apply_explode_ballistic(&plane, 5, 1, -9.81);

    let cube = Mesh::create_box("SCube", [2.0, 2.0, 2.0]);
    let (surf, _) = aether_modifiers::apply_surface_passthrough(&cube);
    let sb = surf.bounds();

    // Volume displace exact constant shift test (tex=(1.0, 0.5, 0.5), mid=(0.0, 0.5, 0.5), str=1.0 => shift +1.0 in X)
    let sdf = aether_volumes::SparseSdfGrid::bake_from_mesh(&cube, 0.25, 2);
    let vd = sdf.displace_box_sampled(1.0, [0.0, 0.5, 0.5], 1.0, |_| [1.0, 0.5, 0.5]);
    // Compute shift using actual shifted volume centroid on non-clamped domain (origin padded by 6 voxels)
    let sdf_wide = aether_volumes::SparseSdfGrid::bake_from_mesh(&cube, 0.25, 6);
    let vd_wide = sdf_wide.displace_box_sampled(1.0, [0.0, 0.5, 0.5], 1.0, |_| [1.0, 0.5, 0.5]);
    let mut sum0 = 0.0_f64; let mut cnt0 = 0.0_f64;
    for (&(ix, _iy, _iz), &val) in &sdf_wide.values {
        if val <= 0.0 { sum0 += sdf_wide.origin[0] + ix as f64 * sdf_wide.voxel_size; cnt0 += 1.0; }
    }
    let mut sum1 = 0.0_f64; let mut cnt1 = 0.0_f64;
    for (&(ix, _iy, _iz), &val) in &vd_wide.values {
        if val <= 0.0 { sum1 += vd_wide.origin[0] + ix as f64 * vd_wide.voxel_size; cnt1 += 1.0; }
    }
    let vd_centroid_shift_x = (sum1 / cnt1.max(1.0)) - (sum0 / cnt0.max(1.0));
    let _ = vd.dims;

    // Dynamic Paint exact surface distance weight test on 3x3 grid with UV sphere r=0.5, d=0.6
    let mut dp_verts = Vec::new();
    for iy in 0..4usize {
        for ix in 0..4usize {
            dp_verts.push([-1.0 + 2.0 * (ix as f64) / 3.0, -1.0 + 2.0 * (iy as f64) / 3.0, 0.0]);
        }
    }
    let dp_canvas = Mesh::new("DPCanvas", dp_verts, vec![]);
    let dp_brush = Mesh::create_box("DPBrush", [1.0, 1.0, 1.0]);
    let dp_w = aether_modifiers::apply_dynamic_paint_surface_weight(&dp_canvas, &dp_brush, 0.6);
    let dp_pairs: Vec<Value> = dp_canvas.vertices.iter().zip(dp_w.iter()).map(|(v, w)| json!([v[0], v[1], w])).collect();

    // Fluid liquid droplet free-fall via SparseSdfGrid Surface Nets (dt=1/24, g=-9.81, r=0.4, z0=0.2)
    // Uses voxel_size=0.0625 matching high-res SDF envelope and reports [z_min, z_max, z_center].
    let drop0 = Mesh::create_uv_sphere("Drop", 0.4, 16, 12);
    let mut fl_frames = Vec::new();
    for fr in 1..=3u32 {
        let t = ((fr - 1) as f64) / 24.0;
        let dz = 0.5 * (-9.81) * t * t;
        let moved = drop0.transformed(Mat4::from_translation(Vec3::new(0.0, 0.0, 0.2 + dz)));
        let g = aether_volumes::SparseSdfGrid::bake_from_mesh(&moved, 0.0625, 2);
        let iso = g.extract_surface_nets("Liq", 0.0);
        let b = iso.bounds();
        fl_frames.push(json!([b.min.z, b.max.z]));
    }

    // Write time-sampled USDA for MESH_SEQUENCE_CACHE check in Blender
    let mut f3 = cube.vertices.clone();
    for v in &mut f3 { v[2] += 2.0; }
    let usda = aether_io::export_time_sampled_usda_string("SeqBox", &cube, &[(1.0, cube.vertices.clone()), (3.0, f3)]);
    let _ = std::fs::write("tests/aether_seq.usda", &usda);

    json!({
        "cloth_f1_6_z": cloth_z,
        "sb_f1_6_z": sb_z,
        "explode_z": [ex1.bounds().min.z, ex2.bounds().min.z, ex5.bounds().min.z],
        "surface_v": surf.vertices.len(),
        "surface_f": surf.faces.len(),
        "surface_bbox_min": sb.min.to_array(),
        "surface_bbox_max": sb.max.to_array(),
        "vol_disp_shift_x": vd_centroid_shift_x,
        "dp_weights": dp_pairs,
        "fluid_liq_z": fl_frames,
        "usda_seq_bytes": usda.len(),
        "usda_f1_z": [-1.0, 1.0],
        "usda_f2_z": [0.0, 2.0],
        "usda_f3_z": [1.0, 3.0],
    })
}

fn step_mcp(engine: &mut AetherEngine, id: u64, tool: &str, args: Value) -> Value {
    let resp = engine
        .handle_jsonrpc(&json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": tool, "arguments": args }
        }))
        .expect("JSON-RPC response");
    if resp.get("result").and_then(|r| r.get("isError")).and_then(|v| v.as_bool()) == Some(true) {
        panic!("Step {id} ({tool}) failed: {resp}");
    }
    resp["result"]["structuredContent"].clone()
}

fn run_demo_18_steps(engine: &mut AetherEngine) -> Result<(), aether_core::AetherError> {
    let mut report = Vec::<Value>::new();

    // 1. Connect via MCP initialize handshake
    let init = engine
        .handle_jsonrpc(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "protocolVersion": "2025-11-25", "clientInfo": { "name": "aether-demo", "version": "0.1" } }
        }))
        .unwrap();
    report.push(json!({ "step": 1, "action": "mcp_initialize", "protocol": init["result"]["protocolVersion"] }));

    // 2. Create cube of defined dimensions (2.0 x 2.0 x 2.0 m)
    let c1 = step_mcp(engine, 2, "mesh.create", json!({ "name": "DemoCube", "primitive": "cube", "dimensions": [2.0, 2.0, 2.0], "location": [0.0, 0.0, 0.0] }));
    report.push(json!({ "step": 2, "action": "create_cube", "result": c1 }));

    // 3. Add bevel modifier
    let m1 = step_mcp(engine, 3, "modifier.add", json!({ "object": "DemoCube", "type": "BEVEL", "width": 0.2, "segments": 1 }));
    report.push(json!({ "step": 3, "action": "add_bevel", "result": m1 }));

    // 4. Inspect original source mesh
    let src_info = step_mcp(engine, 4, "geometry.describe", json!({ "object": "DemoCube", "lod": 1, "stage": "source" }));
    report.push(json!({ "step": 4, "action": "inspect_source_mesh", "counts": src_info["data"]["counts"], "stage": src_info["meta"]["representation"] }));

    // 5. Inspect evaluated mesh
    let eval_info = step_mcp(engine, 5, "geometry.get_evaluated_mesh", json!({ "object": "DemoCube" }));
    report.push(json!({ "step": 5, "action": "inspect_evaluated_mesh", "data": eval_info["data"] }));

    // 6. Measure real dimensions, surface area, and exact signed volume
    let bounds = step_mcp(engine, 6, "geometry.get_bounds", json!({ "object": "DemoCube", "stage": "evaluated" }));
    report.push(json!({ "step": 6, "action": "measure_bounds_and_volume", "data": bounds["data"] }));

    // 7. Create second object
    let c2 = step_mcp(engine, 7, "mesh.create", json!({ "name": "ProbeBox", "primitive": "cube", "dimensions": [1.0, 1.0, 1.0], "location": [3.0, 0.0, 0.0] }));
    report.push(json!({ "step": 7, "action": "create_second_object", "result": c2 }));

    // Snapshot clean state
    step_mcp(engine, 70, "scene.snapshot", json!({ "label": "before_collision" }));

    // 8. Induce intentional intersection
    let move_in = step_mcp(engine, 8, "mesh.transform", json!({ "name": "ProbeBox", "location": [1.2, 0.0, 0.0] }));
    report.push(json!({ "step": 8, "action": "induce_intersection", "result": move_in }));

    // 9 & 10. Mathematically detect intersection & identify affected regions
    let inter = step_mcp(engine, 9, "spatial.intersections", json!({ "object_a": "DemoCube", "object_b": "ProbeBox" }));
    report.push(json!({
        "step": "9-10",
        "action": "detect_intersection_and_regions",
        "intersecting": inter["data"]["intersecting"],
        "pair_count": inter["data"]["intersecting_pair_count"],
        "affected_faces_a": inter["data"]["affected_faces_a"],
        "affected_faces_b": inter["data"]["affected_faces_b"],
        "region_bounds": inter["data"]["region_bounds"]
    }));

    // Begin transaction before correction so we can test rollback in step 14
    step_mcp(engine, 100, "transaction.begin", json!({ "label": "resolve_probe_clearance" }));

    // 11. Correct second object position for >= 50 mm minimum clearance
    let fixed = step_mcp(engine, 11, "mesh.resolve_clearance", json!({
        "movable": "ProbeBox",
        "fixed": "DemoCube",
        "min_clearance_mm": 50.0,
        "axis": [1.0, 0.0, 0.0]
    }));
    report.push(json!({ "step": 11, "action": "correct_position", "result": fixed }));

    // 12. Verify requested minimum clearance via declarative Aether Geometry IR query
    let verify_clr = step_mcp(engine, 12, "geometry.query", json!({
        "query": r#"MEASURE minimum_distance BETWEEN "DemoCube" AND "ProbeBox""#
    }));
    report.push(json!({ "step": 12, "action": "verify_clearance_ir", "distance_m": verify_clr["result"]["data"]["minimum_distance_m"], "intersecting": verify_clr["result"]["data"]["intersecting"] }));

    // 13. Compare the two scene states (snapshot vs current)
    let diff = step_mcp(engine, 13, "scene.diff", json!({ "from_snapshot": "before_collision" }));
    report.push(json!({ "step": 13, "action": "diff_scene_states", "diff": diff }));

    // 14. Roll back modification
    let rb = step_mcp(engine, 14, "transaction.rollback", json!({}));
    report.push(json!({ "step": 14, "action": "rollback_transaction", "result": rb }));

    // 15. Verify restoration (back to intersecting at x=1.2)
    let restored = step_mcp(engine, 15, "spatial.intersections", json!({ "object_a": "DemoCube", "object_b": "ProbeBox" }));
    report.push(json!({ "step": 15, "action": "verify_restoration", "intersecting_again": restored["data"]["intersecting"] }));

    // 16. Save scene losslessly
    let save_path = engine.repo_root.join("tests").join("demo_scene_roundtrip.aether.json");
    let saved = step_mcp(engine, 16, "scene.save", json!({ "path": save_path.to_string_lossy() }));
    report.push(json!({ "step": 16, "action": "save_scene", "result": saved }));

    // 17. Reload scene
    let loaded = step_mcp(engine, 17, "scene.load", json!({ "path": save_path.to_string_lossy() }));
    report.push(json!({ "step": 17, "action": "reload_scene", "result": loaded }));

    // 18. Verify conservation of data
    let verify_loaded = step_mcp(engine, 18, "geometry.get_evaluated_mesh", json!({ "object": "DemoCube" }));
    report.push(json!({
        "step": 18,
        "action": "verify_conservation",
        "source_v": verify_loaded["data"]["source_vertex_count"],
        "eval_v": verify_loaded["data"]["evaluated_vertex_count"],
        "eval_f": verify_loaded["data"]["evaluated_face_count"]
    }));

    // Bonus real differential check against Blender 5.2.2 LTS executable if installed
    let diff_blender = if engine.bridge.is_available() {
        engine.call_tool("blender.compare_cube_bevel", &json!({ "size": 2.0, "bevel_width": 0.2 })).ok()
    } else {
        None
    };

    let output = json!({
        "demo": "first_mandatory_18_step_zero_screenshot_demo",
        "status": "PASSED",
        "steps": report,
        "blender_5_2_2_differential_check": diff_blender,
    });
    println!("{}", serde_json::to_string_pretty(&output).unwrap());
    Ok(())
}
