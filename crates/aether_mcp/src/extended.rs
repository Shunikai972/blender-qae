//! Extended MCP tool handlers exposing rigging, materials, multi-pass rendering,
//! physics/VFX, volumes, sculpt, depsgraph, compositor, sequencer, cinematics, audio,
//! safe bpy parsing, glTF/GLB export, and declarative goal solving.

use crate::AetherEngine;
use aether_audio::AudioBuffer;
use aether_cinematics::{analyze_subject_framing, check_axis_continuity};
use aether_compositor::ImageBuffer;
use aether_core::AetherError;
use aether_depsgraph::{DegComponent, DegNodeKey, Depsgraph};
use aether_geometry::Bvh;
use aether_dna::{write_action_fcurve_blend_v5, write_armature_action_blend_v5, write_mesh_with_modifiers_blend_v5, export_blend_scene, BlendBoneItem, BlendKeyframeItem, BlendMeshItem, BlendModItem};
use aether_io::{export_alembic_ogawa_with_template, export_exr_multilayer_f32, export_exr_rgb_f32, export_exr_rgb_f32_rle, export_exr_rgb_f32_zip, export_exr_rgba_f16, export_fbx_ascii_string, export_fbx_binary, export_glb_binary, export_scene_glb_binary, export_scene_glb_pbr_anim, export_scene_usda_string, export_scene_usda_with_materials, export_skinned_glb, export_textured_glb, export_usda_string, import_alembic_ogawa, import_fbx_binary, import_usda_string, GlbPbrItem, GlbSkinItem};
use aether_materials::{PrincipledBsdf, ProceduralMaterial, ShaderPattern};
use aether_math::Vec3;
use aether_modifiers::apply_shrinkwrap_nearest;
use aether_physics::{ClothSimulation, ForceField};
use aether_python::parse_safe_bpy_script;
use aether_render::{draw_workbench_wireframe, pick_pixel, render_multipass, Camera, Light, LightKind, RenderObject};
use aether_rigging::{diagnose_deformation, eval_driver_expr, Armature, Bone, PoseTransform, SkinningMethod};
use std::collections::BTreeMap;
use aether_sculpt::{apply_sculpt_stroke, BrushFalloff, SculptBrush, SculptStrokeParams};
use aether_sequencer::{SequenceTimeline, Strip, StripKind};
use aether_volumes::{SmokeGrid, SparseSdfGrid};
use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

pub fn dispatch_extended_tool(engine: &mut AetherEngine, name: &str, args: &Value) -> Option<Result<Value, AetherError>> {
    let res = match name {
        "io.export_glb" => {
            let obj_name = req_s(args, "object");
            let path = req_s(args, "path");
            match (obj_name, path) {
                (Ok(o), Ok(p)) => match engine.scene.find_by_name(&o) {
                    Some(obj) => {
                        let (m, _) = obj.evaluate_world_mesh();
                        let glb = export_glb_binary(&m);
                        let pb = PathBuf::from(&p);
                        if let Some(par) = pb.parent() { let _ = fs::create_dir_all(par); }
                        fs::write(&pb, &glb).map_err(|e| AetherError::IoError(e.to_string())).map(|_| {
                            json!({ "exported_path": p, "bytes": glb.len(), "format": "glb_2.0", "backend": "rust_native" })
                        })
                    }
                    None => Err(AetherError::NotFound(format!("Object '{o}'"))),
                },
                (Err(e), _) | (_, Err(e)) => Err(e),
            }
        }
        "io.export_usda" => {
            match (req_s(args, "object"), req_s(args, "path")) {
                (Ok(o), Ok(p)) => match engine.scene.find_by_name(&o) {
                    Some(obj) => {
                        let (m, _) = obj.evaluate_world_mesh();
                        let usda = export_usda_string(&m);
                        let pb = PathBuf::from(&p);
                        if let Some(par) = pb.parent() { let _ = fs::create_dir_all(par); }
                        fs::write(&pb, &usda).map_err(|e| AetherError::IoError(e.to_string())).map(|_| {
                            json!({ "exported_path": p, "bytes": usda.len(), "format": "usda_1.0", "backend": "rust_native" })
                        })
                    }
                    None => Err(AetherError::NotFound(format!("Object '{o}'"))),
                },
                (Err(e), _) | (_, Err(e)) => Err(e),
            }
        }
        "io.import_usda" => {
            match req_s(args, "path") {
                Ok(p) => fs::read_to_string(&p)
                    .map_err(|e| AetherError::IoError(e.to_string()))
                    .and_then(|txt| {
                        let fallback = args.get("name").and_then(|v| v.as_str()).unwrap_or("ImportedUSDA");
                        let m = import_usda_string(&txt, fallback)?;
                        let name = args.get("name").and_then(|v| v.as_str()).unwrap_or(&m.name).to_string();
                        let id = engine.scene.add_object(&name, m, aether_math::Transform::default());
                        Ok(json!({ "object_id": id.to_string(), "name": name, "format": "usda_1.0", "backend": "rust_native" }))
                    }),
                Err(e) => Err(e),
            }
        }
        "io.import_alembic" => {
            match req_s(args, "path") {
                Ok(p) => fs::read(&p)
                    .map_err(|e| AetherError::IoError(e.to_string()))
                    .and_then(|bytes| {
                        let fallback = args.get("name").and_then(|v| v.as_str()).unwrap_or("AbcMesh");
                        let m = import_alembic_ogawa(&bytes, fallback)?;
                        let name = m.name.clone();
                        let (v, f) = (m.vertices.len(), m.faces.len());
                        let id = engine.scene.add_object(&name, m, aether_math::Transform::default());
                        Ok(json!({ "object_id": id.to_string(), "name": name, "vertices": v, "faces": f, "format": "alembic_ogawa", "backend": "rust_native" }))
                    }),
                Err(e) => Err(e),
            }
        }
        "io.export_alembic" => {
            match (req_s(args, "object"), req_s(args, "path")) {
                (Ok(o), Ok(p)) => match engine.scene.find_by_name(&o) {
                    Some(obj) => {
                        let (mesh, _) = obj.evaluate_world_mesh();
                        fs::read(engine.repo_root.join("tests").join("ref_tri_522.abc"))
                            .map_err(|e| AetherError::IoError(e.to_string()))
                            .and_then(|tpl| export_alembic_ogawa_with_template(&tpl, &mesh))
                            .and_then(|bytes| {
                                let pb = PathBuf::from(&p);
                                if let Some(par) = pb.parent() { let _ = fs::create_dir_all(par); }
                                fs::write(&pb, &bytes).map_err(|e| AetherError::IoError(e.to_string()))?;
                                Ok(json!({ "exported_path": p, "bytes": bytes.len(), "vertices": mesh.vertices.len(), "faces": mesh.faces.len(), "format": "alembic_ogawa", "backend": "rust_native" }))
                            })
                    }
                    None => Err(AetherError::NotFound(format!("Object '{o}'"))),
                },
                (Err(e), _) | (_, Err(e)) => Err(e),
            }
        }
        "io.export_exr" => {
            match req_s(args, "path") {
                Ok(p) => {
                    let width = (args.get("width").and_then(|v| v.as_u64()).unwrap_or(64) as u32).min(512);
                    let height = (args.get("height").and_then(|v| v.as_u64()).unwrap_or(48) as u32).min(512);
                    let cam = Camera::default();
                    let objs: Vec<RenderObject> = engine.scene.objects.values().enumerate().map(|(i, o)| {
                        RenderObject::new(o.id, &o.name, o.evaluate_world_mesh().0, i as u32, PrincipledBsdf::default())
                    }).collect();
                    let lights = vec![Light { name: "Key".into(), position: [4.0, -4.0, 6.0], color: [1.0, 0.98, 0.95], energy: 900.0, kind: LightKind::Point }];
                    let buf = render_multipass(&objs, &lights, &cam, width, height, 2);
                    export_exr_rgb_f32(width, height, &buf.rgb).and_then(|bytes| {
                        let pb = PathBuf::from(&p);
                        if let Some(par) = pb.parent() { let _ = fs::create_dir_all(par); }
                        fs::write(&pb, &bytes).map_err(|e| AetherError::IoError(e.to_string()))?;
                        Ok(json!({ "exported_path": p, "width": width, "height": height, "bytes": bytes.len(), "format": "openexr_v2_f32_uncompressed", "backend": "rust_native" }))
                    })
                }
                Err(e) => Err(e),
            }
        }
        "io.export_exr_rle" => {
            match req_s(args, "path") {
                Ok(p) => {
                    let width = (args.get("width").and_then(|v| v.as_u64()).unwrap_or(64) as u32).min(512);
                    let height = (args.get("height").and_then(|v| v.as_u64()).unwrap_or(48) as u32).min(512);
                    let cam = Camera::default();
                    let objs: Vec<RenderObject> = engine.scene.objects.values().enumerate().map(|(i, o)| {
                        RenderObject::new(o.id, &o.name, o.evaluate_world_mesh().0, i as u32, PrincipledBsdf::default())
                    }).collect();
                    let lights = vec![Light { name: "Key".into(), position: [4.0, -4.0, 6.0], color: [1.0, 0.98, 0.95], energy: 900.0, kind: LightKind::Point }];
                    let buf = render_multipass(&objs, &lights, &cam, width, height, 2);
                    export_exr_rgb_f32_rle(width, height, &buf.rgb).and_then(|bytes| {
                        let pb = PathBuf::from(&p);
                        if let Some(par) = pb.parent() { let _ = fs::create_dir_all(par); }
                        fs::write(&pb, &bytes).map_err(|e| AetherError::IoError(e.to_string()))?;
                        Ok(json!({ "exported_path": p, "width": width, "height": height, "bytes": bytes.len(), "format": "openexr_v2_f32_rle", "backend": "rust_native" }))
                    })
                }
                Err(e) => Err(e),
            }
        }
        "io.export_exr_zip" => {
            match req_s(args, "path") {
                Ok(p) => {
                    let width = (args.get("width").and_then(|v| v.as_u64()).unwrap_or(64) as u32).min(512);
                    let height = (args.get("height").and_then(|v| v.as_u64()).unwrap_or(48) as u32).min(512);
                    let cam = Camera::default();
                    let objs: Vec<RenderObject> = engine.scene.objects.values().enumerate().map(|(i, o)| {
                        RenderObject::new(o.id, &o.name, o.evaluate_world_mesh().0, i as u32, PrincipledBsdf::default())
                    }).collect();
                    let lights = vec![Light { name: "Key".into(), position: [4.0, -4.0, 6.0], color: [1.0, 0.98, 0.95], energy: 900.0, kind: LightKind::Point }];
                    let buf = render_multipass(&objs, &lights, &cam, width, height, 2);
                    export_exr_rgb_f32_zip(width, height, &buf.rgb).and_then(|bytes| {
                        let pb = PathBuf::from(&p);
                        if let Some(par) = pb.parent() { let _ = fs::create_dir_all(par); }
                        fs::write(&pb, &bytes).map_err(|e| AetherError::IoError(e.to_string()))?;
                        Ok(json!({ "exported_path": p, "width": width, "height": height, "bytes": bytes.len(), "format": "openexr_v2_f32_zip", "backend": "rust_native" }))
                    })
                }
                Err(e) => Err(e),
            }
        }
        "io.export_exr_f16" => {
            match req_s(args, "path") {
                Ok(p) => {
                    let width = (args.get("width").and_then(|v| v.as_u64()).unwrap_or(64) as u32).min(512);
                    let height = (args.get("height").and_then(|v| v.as_u64()).unwrap_or(48) as u32).min(512);
                    let cam = Camera::default();
                    let objs: Vec<RenderObject> = engine.scene.objects.values().enumerate().map(|(i, o)| {
                        RenderObject::new(o.id, &o.name, o.evaluate_world_mesh().0, i as u32, PrincipledBsdf::default())
                    }).collect();
                    let lights = vec![Light { name: "Key".into(), position: [4.0, -4.0, 6.0], color: [1.0, 0.98, 0.95], energy: 900.0, kind: LightKind::Point }];
                    let buf = render_multipass(&objs, &lights, &cam, width, height, 2);
                    let rgba: Vec<[f32; 4]> = buf.rgb.iter().zip(buf.object_ids.iter()).map(|(&rgb, oid)| [rgb[0], rgb[1], rgb[2], if oid.is_some() { 1.0 } else { 0.0 }]).collect();
                    export_exr_rgba_f16(width, height, &rgba).and_then(|bytes| {
                        let pb = PathBuf::from(&p);
                        if let Some(par) = pb.parent() { let _ = fs::create_dir_all(par); }
                        fs::write(&pb, &bytes).map_err(|e| AetherError::IoError(e.to_string()))?;
                        Ok(json!({ "exported_path": p, "width": width, "height": height, "bytes": bytes.len(), "format": "openexr_v2_rgba_f16_uncompressed", "backend": "rust_native" }))
                    })
                }
                Err(e) => Err(e),
            }
        }
        "io.export_scene_usda" => {
            match req_s(args, "path") {
                Ok(p) => {
                    let owned: Vec<(String, aether_geometry::Mesh)> = engine.scene.objects.values().map(|o| (o.name.clone(), o.evaluate_world_mesh().0)).collect();
                    let refs: Vec<(&str, &aether_geometry::Mesh)> = owned.iter().map(|(n, m)| (n.as_str(), m)).collect();
                    let usda = export_scene_usda_string(&refs);
                    let pb = PathBuf::from(&p);
                    if let Some(par) = pb.parent() { let _ = fs::create_dir_all(par); }
                    fs::write(&pb, &usda).map_err(|e| AetherError::IoError(e.to_string())).map(|_| {
                        json!({ "exported_path": p, "object_count": refs.len(), "bytes": usda.len(), "format": "usda_1.0_scene", "backend": "rust_native" })
                    })
                }
                Err(e) => Err(e),
            }
        }
        "io.export_scene_glb" => {
            match req_s(args, "path") {
                Ok(p) => {
                    let owned: Vec<(String, aether_geometry::Mesh)> = engine.scene.objects.values().map(|o| (o.name.clone(), o.evaluate_world_mesh().0)).collect();
                    let refs: Vec<(&str, &aether_geometry::Mesh)> = owned.iter().map(|(n, m)| (n.as_str(), m)).collect();
                    let glb = export_scene_glb_binary(&refs);
                    let pb = PathBuf::from(&p);
                    if let Some(par) = pb.parent() { let _ = fs::create_dir_all(par); }
                    fs::write(&pb, &glb).map_err(|e| AetherError::IoError(e.to_string())).map(|_| {
                        json!({ "exported_path": p, "object_count": refs.len(), "bytes": glb.len(), "format": "glb_2.0_scene", "backend": "rust_native" })
                    })
                }
                Err(e) => Err(e),
            }
        }
        "io.export_fbx" => {
            match req_s(args, "path") {
                Ok(p) => {
                    let owned: Vec<(String, aether_geometry::Mesh)> = engine.scene.objects.values().map(|o| (o.name.clone(), o.evaluate_world_mesh().0)).collect();
                    let refs: Vec<(&str, &aether_geometry::Mesh)> = owned.iter().map(|(n, m)| (n.as_str(), m)).collect();
                    let fbx = export_fbx_ascii_string(&refs);
                    let pb = PathBuf::from(&p);
                    if let Some(par) = pb.parent() { let _ = fs::create_dir_all(par); }
                    fs::write(&pb, &fbx).map_err(|e| AetherError::IoError(e.to_string())).map(|_| {
                        json!({ "exported_path": p, "object_count": refs.len(), "bytes": fbx.len(), "format": "fbx_7.4_ascii", "backend": "rust_native" })
                    })
                }
                Err(e) => Err(e),
            }
        }
        "io.export_fbx_binary" => {
            match req_s(args, "path") {
                Ok(p) => {
                    let owned: Vec<(String, aether_geometry::Mesh)> = engine.scene.objects.values().map(|o| (o.name.clone(), o.evaluate_world_mesh().0)).collect();
                    let refs: Vec<(&str, &aether_geometry::Mesh)> = owned.iter().map(|(n, m)| (n.as_str(), m)).collect();
                    let bytes = export_fbx_binary(&refs);
                    let pb = PathBuf::from(&p);
                    if let Some(par) = pb.parent() { let _ = fs::create_dir_all(par); }
                    fs::write(&pb, &bytes).map_err(|e| AetherError::IoError(e.to_string())).map(|_| {
                        json!({ "exported_path": p, "object_count": refs.len(), "bytes": bytes.len(), "format": "fbx_7.4_binary", "backend": "rust_native" })
                    })
                }
                Err(e) => Err(e),
            }
        }
        "io.import_fbx" => {
            match req_s(args, "path") {
                Ok(p) => fs::read(&p)
                    .map_err(|e| AetherError::IoError(e.to_string()))
                    .and_then(|bytes| {
                        let meshes = import_fbx_binary(&bytes)?;
                        let mut names = Vec::new();
                        for m in meshes {
                            let n = m.name.clone();
                            engine.scene.add_object(&n, m, aether_math::Transform::default());
                            names.push(n);
                        }
                        Ok(json!({ "imported_objects": names, "format": "fbx_binary", "backend": "rust_native" }))
                    }),
                Err(e) => Err(e),
            }
        }
        "io.export_blend_mods" => {
            match (req_s(args, "object"), req_s(args, "path")) {
                (Ok(o), Ok(p)) => match engine.scene.find_by_name(&o) {
                    Some(obj) => {
                        let tpl = engine.repo_root.join("tests").join("ref_cube_522.blend");
                        let mods = [
                            BlendModItem::Bevel { name: "Bevel", width: args.get("bevel_width").and_then(|v| v.as_f64()).unwrap_or(0.1) as f32, segments: args.get("bevel_segments").and_then(|v| v.as_i64()).unwrap_or(1) as i32 },
                            BlendModItem::Subsurf { name: "Subsurf", levels: args.get("subsurf_levels").and_then(|v| v.as_i64()).unwrap_or(1) as i16, render_levels: 2 },
                        ];
                        write_mesh_with_modifiers_blend_v5(&tpl, &PathBuf::from(&p), &obj.name, &obj.source_mesh, obj.transform, &mods, true).map(|bytes| {
                            json!({ "exported_path": p, "object": o, "bytes": bytes, "modifiers": ["BEVEL", "SUBSURF"], "format": "BLENDER17-01v0502", "backend": "rust_native_aether_dna_writer" })
                        })
                    }
                    None => Err(AetherError::NotFound(format!("Object '{o}'"))),
                },
                (Err(e), _) | (_, Err(e)) => Err(e),
            }
        }
        "io.export_glb_pbr_anim" => {
            match req_s(args, "path") {
                Ok(p) => {
                    let owned: Vec<(String, aether_geometry::Mesh)> = engine.scene.objects.values().map(|o| (o.name.clone(), o.evaluate_world_mesh().0)).collect();
                    let col = args.get("base_color").and_then(|v| v.as_array()).and_then(|a| {
                        Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32, 1.0])
                    }).unwrap_or([0.8, 0.8, 0.8, 1.0]);
                    let met = args.get("metallic").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                    let rgh = args.get("roughness").and_then(|v| v.as_f64()).unwrap_or(0.5) as f32;
                    let keys: [(f32, [f32; 3]); 0] = [];
                    let items: Vec<GlbPbrItem<'_>> = owned.iter().map(|(n, m)| GlbPbrItem { name: n.as_str(), mesh: m, base_color: col, metallic: met, roughness: rgh, translation_keys: &keys }).collect();
                    let bytes = export_scene_glb_pbr_anim(&items);
                    let pb = PathBuf::from(&p);
                    if let Some(par) = pb.parent() { let _ = fs::create_dir_all(par); }
                    fs::write(&pb, &bytes).map_err(|e| AetherError::IoError(e.to_string())).map(|_| {
                        json!({ "exported_path": p, "object_count": items.len(), "bytes": bytes.len(), "format": "glb_2.0_pbr", "backend": "rust_native" })
                    })
                }
                Err(e) => Err(e),
            }
        }
        "io.export_skinned_glb" => {
            match (req_s(args, "object"), req_s(args, "path")) {
                (Ok(o), Ok(p)) => match engine.scene.find_by_name(&o) {
                    Some(obj) => {
                        let (m, _) = obj.evaluate_world_mesh();
                        let b = m.bounds();
                        let cx = 0.5 * (b.min.x + b.max.x);
                        let cy = 0.5 * (b.min.y + b.max.y);
                        let cz = 0.5 * (b.min.z + b.max.z);
                        let mut arm = Armature::new(format!("{o}_Rig"));
                        arm.add_bone(Bone::new("Root", None, [cx, cy, b.min.z], [cx, cy, cz]));
                        arm.add_bone(Bone::new("Upper", Some("Root".into()), [cx, cy, cz], [cx, cy, b.max.z]));
                        let weights = arm.auto_weights(&m);
                        let angle = args.get("bend_angle_rad").and_then(|v| v.as_f64()).unwrap_or(std::f64::consts::FRAC_PI_4) as f32;
                        let half = 0.5 * angle;
                        let rkeys = [
                            (0.0_f32, 1usize, [0.0, 0.0, 0.0, 1.0]),
                            (1.0, 1, [0.0, 0.0, half.sin(), half.cos()]),
                        ];
                        let bytes = export_skinned_glb(&GlbSkinItem {
                            name: &o,
                            mesh: &m,
                            armature: &arm,
                            weights: &weights,
                            bone_rot_keys: &rkeys,
                        });
                        let pb = PathBuf::from(&p);
                        if let Some(par) = pb.parent() { let _ = fs::create_dir_all(par); }
                        fs::write(&pb, &bytes).map_err(|e| AetherError::IoError(e.to_string())).map(|_| {
                            json!({ "exported_path": p, "bones": arm.bones.len(), "vertices": m.vertices.len(), "action": "AetherRigAnim", "bytes": bytes.len(), "format": "glb_2.0_skinned_anim", "backend": "rust_native" })
                        })
                    }
                    None => Err(AetherError::NotFound(format!("Object '{o}'"))),
                },
                (Err(e), _) | (_, Err(e)) => Err(e),
            }
        }
        "io.export_blend_rig" => {
            match req_s(args, "path") {
                Ok(p) => {
                    let tpl = engine.repo_root.join("tests").join("tpl_rig_522.blend");
                    let arm_name = args.get("armature_name").and_then(|v| v.as_str()).unwrap_or("AetherRig");
                    let act_name = args.get("action_name").and_then(|v| v.as_str()).unwrap_or("AetherAction");
                    let compress = args.get("compress_zstd").and_then(|v| v.as_bool()).unwrap_or(true);
                    let bones = [
                        BlendBoneItem { name: "Root", parent_index: None, head: [0.0, 0.0, 0.0], tail: [0.0, 0.0, 1.0] },
                        BlendBoneItem { name: "Spine", parent_index: Some(0), head: [0.0, 0.0, 1.0], tail: [0.0, 0.0, 2.0] },
                        BlendBoneItem { name: "Arm_L", parent_index: Some(1), head: [0.2, 0.0, 1.9], tail: [1.2, 0.0, 1.9] },
                    ];
                    write_armature_action_blend_v5(&tpl, &PathBuf::from(&p), arm_name, act_name, &bones, compress).map(|n| {
                        json!({ "exported_path": p, "armature": arm_name, "action": act_name, "bones": bones.len(), "bytes": n, "compressed_zstd": compress, "backend": "rust_native" })
                    })
                }
                Err(e) => Err(e),
            }
        }
        "io.export_blend_anim" => {
            match req_s(args, "path") {
                Ok(p) => {
                    let tpl = engine.repo_root.join("tests").join("tpl_anim_522.blend");
                    let act_name = args.get("action_name").and_then(|v| v.as_str()).unwrap_or("AetherCurveAct");
                    let compress = args.get("compress_zstd").and_then(|v| v.as_bool()).unwrap_or(true);
                    let kfs = [
                        BlendKeyframeItem { frame: 1.0, value: 0.0, left_handle: [-1.0, 0.0], right_handle: [3.0, 0.0], ipo: 1 },
                        BlendKeyframeItem { frame: 11.0, value: 10.0, left_handle: [9.0, 10.0], right_handle: [13.0, 10.0], ipo: 1 },
                        BlendKeyframeItem { frame: 21.0, value: -5.0, left_handle: [19.0, -5.0], right_handle: [23.0, -5.0], ipo: 0 },
                    ];
                    write_action_fcurve_blend_v5(&tpl, &PathBuf::from(&p), act_name, &kfs, compress).map(|n| {
                        json!({ "exported_path": p, "action": act_name, "keyframes": kfs.len(), "bytes": n, "compressed_zstd": compress, "backend": "rust_native" })
                    })
                }
                Err(e) => Err(e),
            }
        }
        "io.export_textured_glb" => {
            match (req_s(args, "object"), req_s(args, "path")) {
                (Ok(o), Ok(p)) => match engine.scene.find_by_name(&o) {
                    Some(obj) => {
                        let (m, _) = obj.evaluate_world_mesh();
                        let rgba = [255u8, 64, 32, 255, 32, 220, 96, 255, 48, 96, 255, 255, 240, 220, 64, 255];
                        let bytes = export_textured_glb(&o, &m, 2, 2, &rgba);
                        let pb = PathBuf::from(&p);
                        if let Some(par) = pb.parent() { let _ = fs::create_dir_all(par); }
                        fs::write(&pb, &bytes).map_err(|e| AetherError::IoError(e.to_string())).map(|_| {
                            json!({ "exported_path": p, "bytes": bytes.len(), "texture": "2x2_png_rgba8", "format": "glb_2.0_textured", "backend": "rust_native" })
                        })
                    }
                    None => Err(AetherError::NotFound(format!("Object '{o}'"))),
                },
                (Err(e), _) | (_, Err(e)) => Err(e),
            }
        }
        "io.export_usda_materials" => {
            match req_s(args, "path") {
                Ok(p) => {
                    let owned: Vec<(String, aether_geometry::Mesh)> = engine.scene.objects.values().map(|o| (o.name.clone(), o.evaluate_world_mesh().0)).collect();
                    let col = args.get("base_color").and_then(|v| v.as_array()).and_then(|a| {
                        Some([a.first()?.as_f64()? as f32, a.get(1)?.as_f64()? as f32, a.get(2)?.as_f64()? as f32])
                    }).unwrap_or([0.8, 0.8, 0.8]);
                    let met = args.get("metallic").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
                    let rgh = args.get("roughness").and_then(|v| v.as_f64()).unwrap_or(0.5) as f32;
                    let items: Vec<(&str, &aether_geometry::Mesh, [f32; 3], f32, f32)> = owned.iter().map(|(n, m)| (n.as_str(), m, col, met, rgh)).collect();
                    let usda = export_scene_usda_with_materials(&items);
                    let pb = PathBuf::from(&p);
                    if let Some(par) = pb.parent() { let _ = fs::create_dir_all(par); }
                    fs::write(&pb, &usda).map_err(|e| AetherError::IoError(e.to_string())).map(|_| {
                        json!({ "exported_path": p, "object_count": items.len(), "bytes": usda.len(), "format": "usda_1.0_usdpreviewsurface", "backend": "rust_native" })
                    })
                }
                Err(e) => Err(e),
            }
        }
        "render.workbench_wireframe" => {
            let width = (args.get("width").and_then(|v| v.as_u64()).unwrap_or(128) as u32).min(1024);
            let height = (args.get("height").and_then(|v| v.as_u64()).unwrap_or(96) as u32).min(1024);
            let cam = Camera::default();
            let owned: Vec<aether_geometry::Mesh> = engine.scene.objects.values().map(|o| o.evaluate_world_mesh().0).collect();
            let refs: Vec<&aether_geometry::Mesh> = owned.iter().collect();
            let (rgba, edges_drawn) = draw_workbench_wireframe(&refs, &cam, width, height, [20, 24, 30, 255], [120, 220, 160, 255]);
            let lit = rgba.chunks_exact(4).filter(|p| p == &[120, 220, 160, 255]).count();
            Ok(json!({ "width": width, "height": height, "edges_drawn": edges_drawn, "lit_pixels": lit, "backend": "rust_native_cpu_workbench" }))
        }
        "io.export_exr_multilayer" => {
            match req_s(args, "path") {
                Ok(p) => {
                    let width = (args.get("width").and_then(|v| v.as_u64()).unwrap_or(64) as u32).min(512);
                    let height = (args.get("height").and_then(|v| v.as_u64()).unwrap_or(48) as u32).min(512);
                    let cam = Camera::default();
                    let objs: Vec<RenderObject> = engine.scene.objects.values().enumerate().map(|(i, o)| {
                        RenderObject::new(o.id, &o.name, o.evaluate_world_mesh().0, i as u32, PrincipledBsdf::default())
                    }).collect();
                    let lights = vec![Light { name: "Key".into(), position: [4.0, -4.0, 6.0], color: [1.0, 0.98, 0.95], energy: 900.0, kind: LightKind::Point }];
                    let buf = render_multipass(&objs, &lights, &cam, width, height, 2);
                    export_exr_multilayer_f32(width, height, &buf.rgb, &buf.depth, &buf.normals).and_then(|bytes| {
                        let pb = PathBuf::from(&p);
                        if let Some(par) = pb.parent() { let _ = fs::create_dir_all(par); }
                        fs::write(&pb, &bytes).map_err(|e| AetherError::IoError(e.to_string()))?;
                        Ok(json!({ "exported_path": p, "width": width, "height": height, "layers": ["beauty", "depth", "normal"], "bytes": bytes.len(), "format": "openexr_v2_multilayer_f32", "backend": "rust_native" }))
                    })
                }
                Err(e) => Err(e),
            }
        }
        "io.export_blend_multi" => {
            match req_s(args, "path") {
                Ok(p) => {
                    let owned: Vec<(String, aether_geometry::Mesh, aether_math::Transform)> = engine.scene.objects.values()
                        .map(|o| (o.name.clone(), o.evaluate_local_mesh().0, o.transform)).collect();
                    let items: Vec<BlendMeshItem<'_>> = owned.iter()
                        .map(|(n, m, tr)| BlendMeshItem { name: n.as_str(), mesh: m, transform: *tr }).collect();
                    let compress = args.get("compress_zstd").and_then(|v| v.as_bool()).unwrap_or(true);
                    export_blend_scene(&items, engine.scene.fps.round() as i16, compress).and_then(|bytes| {
                        std::fs::write(&p,&bytes).map_err(|e|AetherError::IoError(e.to_string()))?;
                        Ok(json!({ "exported_path": p, "object_count": items.len(), "compressed_zstd": compress, "bytes": bytes.len(), "format": "BLENDER17-01v0502", "backend": "rust_native_aether_dna_writer" }))
                    })
                }
                Err(e) => Err(e),
            }
        }
        "rna.stats" => Ok(json!({
            "blender_version": aether_rna::BLENDER_RNA_VERSION,
            "struct_count": aether_rna::count(),
            "total_properties_declared": aether_rna::total_properties_declared(),
            "total_functions_declared": aether_rna::total_functions_declared(),
            "modifier_subtypes": aether_rna::subtypes_of("Modifier").len(),
            "backend": "rust_native_aether_rna"
        })),
        "rna.search" => {
            let q = args.get("query").and_then(|v| v.as_str()).unwrap_or("");
            let limit = (args.get("limit").and_then(|v| v.as_u64()).unwrap_or(20) as usize).min(100);
            let hits = aether_rna::search(q, limit);
            Ok(json!({ "query": q, "total_structs": aether_rna::count(), "matches": hits, "backend": "rust_native_aether_rna" }))
        }
        "rna.describe" => {
            match req_s(args, "identifier") {
                Ok(id) => match aether_rna::get_struct(&id) {
                    Some(info) => Ok(json!({ "struct": info, "ancestors": aether_rna::ancestors(&id), "subtypes": aether_rna::subtypes_of(&id).iter().map(|s| s.identifier).collect::<Vec<_>>(), "backend": "rust_native_aether_rna" })),
                    None => Err(AetherError::NotFound(format!("RNA struct '{id}'"))),
                },
                Err(e) => Err(e),
            }
        }
        "rna.properties" => {
            match req_s(args, "struct_id") {
                Ok(sid) => {
                    let props = aether_rna::properties_of(&sid);
                    Ok(json!({ "struct_id": sid, "count": props.len(), "properties": props, "backend": "rust_native" }))
                }
                Err(e) => Err(e),
            }
        }
        "rna.validate_property" => {
            match (req_s(args, "struct_id"), req_s(args, "property")) {
                (Ok(sid), Ok(pid)) => {
                    if let Some(num) = args.get("number").and_then(|v| v.as_f64()) {
                        match aether_rna::validate_float_prop(&sid, &pid, num) {
                            Ok(v) => Ok(json!({ "valid": true, "value": v, "struct_id": sid, "property": pid, "backend": "rust_native" })),
                            Err(msg) => Ok(json!({ "valid": false, "error": msg, "struct_id": sid, "property": pid, "backend": "rust_native" })),
                        }
                    } else if let Some(it) = args.get("enum_item").and_then(|v| v.as_str()) {
                        match aether_rna::validate_enum_prop(&sid, &pid, it) {
                            Ok(v) => Ok(json!({ "valid": true, "enum_item": v, "struct_id": sid, "property": pid, "backend": "rust_native" })),
                            Err(msg) => Ok(json!({ "valid": false, "error": msg, "struct_id": sid, "property": pid, "backend": "rust_native" })),
                        }
                    } else {
                        Err(AetherError::InvalidInput("Provide either 'number' or 'enum_item'".into()))
                    }
                }
                (Err(e), _) | (_, Err(e)) => Err(e),
            }
        }
        "material.eval_shader" => {
            let pattern = args.get("pattern").and_then(|v| v.as_str()).unwrap_or("checker").to_ascii_lowercase();
            let scale = args.get("scale").and_then(|v| v.as_f64()).unwrap_or(2.0);
            let pos = opt_v3(args, "position").unwrap_or([0.25, 0.25, 0.25]);
            let albedo_node = match pattern.as_str() {
                "noise" => ShaderPattern::Noise { scale, color_a: [0.1, 0.1, 0.1], color_b: [0.9, 0.85, 0.7] },
                "voronoi" => ShaderPattern::Voronoi { scale, color_a: [0.05, 0.1, 0.2], color_b: [0.8, 0.9, 1.0] },
                _ => ShaderPattern::Checker { scale, color_a: [0.1, 0.1, 0.1], color_b: [0.9, 0.9, 0.9] },
            };
            let pm = ProceduralMaterial { bsdf: PrincipledBsdf::default(), albedo_node, roughness_scale: Some(scale) };
            let bsdf = pm.evaluate_at(Vec3::from_array(pos));
            Ok(json!({ "pattern": pattern, "position": pos, "bsdf": bsdf, "backend": "rust_native" }))
        }
        "rig.apply_constraint" => {
            match req_s(args, "object") {
                Ok(o) => {
                    let kind=match args.get("kind").and_then(Value::as_str) {
                        Some(k) if !k.is_empty()=>k.to_ascii_uppercase(),
                        _=>return Some(Err(AetherError::InvalidInput("Explicit checked constraint kind required; no implicit Floor".into()))),
                    };
                    if kind=="TRACK_TO" { return Some(crate::ops_codex_w2_track_to::apply(engine,&o,args)); }
                    crate::ops_codex_w2_copy_limits::apply(engine,&o,&kind,args)
                }
                Err(e)=>Err(e),
            }
        }
        "rig.eval_driver" => {
            match req_s(args, "expression") {
                Ok(expr) => {
                    let mut vars = BTreeMap::new();
                    vars.insert("frame".to_string(), engine.scene.frame);
                    if let Some(obj) = args.get("vars").and_then(|v| v.as_object()) {
                        for (k, val) in obj {
                            if let Some(f) = val.as_f64() { vars.insert(k.clone(), f); }
                        }
                    }
                    eval_driver_expr(&expr, &vars).map(|v| {
                        json!({ "expression": expr, "value": v, "vars": vars, "safe_arithmetic_only": true, "backend": "rust_native" })
                    })
                }
                Err(e) => Err(e),
            }
        }
        "modifier.boolean" => {
            let (oa, ob, op_s) = (req_s(args, "object_a"), req_s(args, "object_b"), req_s(args, "operation"));
            match (oa, ob, op_s) {
                (Ok(a), Ok(b), Ok(op_name)) => {
                    (|| -> Result<Value,AetherError> {
                        let op=crate::ops_codex_w2_boolean::operation(&op_name.to_ascii_uppercase())?;
                        let out_name=args.get("output_name").and_then(|v|v.as_str()).unwrap_or("BooleanResult");
                        if engine.scene.find_by_name(out_name).is_some(){return Err(AetherError::InvalidInput("Boolean output name already exists".into()))}
                        let (out,note)=crate::ops_codex_w2_boolean::world(engine,&a,&b,op)?;
                        let id=engine.scene.add_object(out_name,out,Default::default());
                        Ok(json!({"object_id":id.to_string(),"name":out_name,"note":note,"backend":"rust_native"}))
                    })()
                }
                _ => Err(AetherError::InvalidInput("Require object_a, object_b, operation".into())),
            }
        }
        "modifier.shrinkwrap" => {
            match (req_s(args, "object"), req_s(args, "target")) {
                (Ok(o), Ok(t)) => {
                    let offset = args.get("offset").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let target_m = engine.scene.find_by_name(&t).map(|x| x.evaluate_world_mesh().0);
                    match (engine.scene.find_by_name_mut(&o), target_m) {
                        (Some(obj), Some(tm)) => {
                            let (wrapped, note) = apply_shrinkwrap_nearest(&obj.source_mesh, &tm, offset);
                            obj.source_mesh = wrapped;
                            engine.scene.bump_revision(format!("shrinkwrap '{o}' -> '{t}'"));
                            Ok(json!({ "object": o, "target": t, "note": note, "backend": "rust_native" }))
                        }
                        _ => Err(AetherError::NotFound("Shrinkwrap object or target missing".into())),
                    }
                }
                _ => Err(AetherError::InvalidInput("Require object and target".into())),
            }
        }
        "rig.validate_ik" => {
            let mut arm = Armature::new("TempRig");
            arm.add_bone(Bone::new("Upper", None, [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]));
            arm.add_bone(Bone::new("Lower", Some("Upper".into()), [0.0, 1.0, 0.0], [0.0, 2.0, 0.0]));
            let tgt = args.get("target").and_then(|v| v.as_array()).and_then(|a| {
                Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
            }).unwrap_or([1.0, 1.0, 0.0]);
            arm.solve_ik_fabrik(&["Upper", "Lower"], tgt, 24, 1e-4).map(|(pts, err)| {
                json!({ "joints": pts, "residual_error_m": err, "backend": "rust_native" })
            })
        }
        "character.check_deformation" => {
            match req_s(args, "object") {
                Ok(o) => match engine.scene.find_by_name(&o) {
                    Some(obj) => {
                        let (rest, _) = obj.evaluate_world_mesh();
                        let b = rest.bounds();
                        let mut arm = Armature::new("AutoRig");
                        arm.add_bone(Bone::new("Root", None, [b.center().x, b.center().y, b.min.z], [b.center().x, b.center().y, b.center().z]));
                        arm.add_bone(Bone::new("Upper", Some("Root".into()), [b.center().x, b.center().y, b.center().z], [b.center().x, b.center().y, b.max.z]));
                        let weights = arm.auto_weights(&rest);
                        let angle = args.get("bend_angle_rad").and_then(|v| v.as_f64()).unwrap_or(0.5);
                        let _ = arm.set_pose("Upper", PoseTransform { rotation_euler: [angle, 0.0, 0.0], ..PoseTransform::default() });
                        let posed = arm.deform_mesh(&rest, &weights, SkinningMethod::DualQuaternion);
                        let diag = diagnose_deformation(&rest, &posed, &weights);
                        Ok(json!({ "object": o, "method": "DualQuaternion", "diagnostics": diag, "backend": "rust_native" }))
                    }
                    None => Err(AetherError::NotFound(format!("Object '{o}'"))),
                },
                Err(e) => Err(e),
            }
        }
        "sculpt.stroke" => {
            match req_s(args, "object") {
                Ok(o) => {
                    let brush = match args.get("brush").and_then(|v| v.as_str()).unwrap_or("INFLATE").to_ascii_uppercase().as_str() {
                        "DRAW" => SculptBrush::Draw,
                        "SMOOTH" => SculptBrush::Smooth,
                        "GRAB" => SculptBrush::Grab,
                        "FLATTEN" => SculptBrush::Flatten,
                        "MASK" => SculptBrush::Mask,
                        _ => SculptBrush::Inflate,
                    };
                    let center = opt_v3(args, "center").unwrap_or([0.0, 0.0, 1.0]);
                    let delta = opt_v3(args, "delta").unwrap_or([0.0, 0.0, 0.0]);
                    let radius = args.get("radius").and_then(|v| v.as_f64()).unwrap_or(0.5);
                    let strength = args.get("strength").and_then(|v| v.as_f64()).unwrap_or(0.2);
                    let sym_x = args.get("symmetry_x").and_then(|v| v.as_bool()).unwrap_or(true);
                    match engine.scene.find_by_name_mut(&o) {
                        Some(obj) => {
                            let mut mask = vec![0.0_f32; obj.source_mesh.vertices.len()];
                            let hit = apply_sculpt_stroke(&mut obj.source_mesh, &mut mask, &SculptStrokeParams {
                                brush, center, delta, radius, strength, falloff: BrushFalloff::Smooth,
                                symmetry_x: sym_x, symmetry_y: false, symmetry_z: false, pinch_factor: 0.5,
                            });
                            engine.scene.bump_revision(format!("sculpt.stroke '{o}'"));
                            Ok(json!({ "object": o, "affected_vertex_hits": hit, "backend": "rust_native" }))
                        }
                        None => Err(AetherError::NotFound(format!("Object '{o}'"))),
                    }
                }
                Err(e) => Err(e),
            }
        }
        "volume.bake_sdf" => {
            match req_s(args, "object") {
                Ok(o) => match engine.scene.find_by_name(&o) {
                    Some(obj) => {
                        let vs = args.get("voxel_size").and_then(|v| v.as_f64()).unwrap_or(0.5);
                        let (m, _) = obj.evaluate_world_mesh();
                        let grid = SparseSdfGrid::bake_from_mesh(&m, vs, 2);
                        Ok(json!({ "object": o, "voxel_size": vs, "dims": grid.dims, "occupied_samples": grid.values.len(), "sign_certainty": grid.sign_certainty, "backend": "rust_native" }))
                    }
                    None => Err(AetherError::NotFound(format!("Object '{o}'"))),
                },
                Err(e) => Err(e),
            }
        }
        "simulation.run_cloth" => {
            match req_s(args, "object") {
                Ok(o) => {
                    let steps = args.get("steps").and_then(|v| v.as_u64()).unwrap_or(10) as usize;
                    let dt = args.get("dt").and_then(|v| v.as_f64()).unwrap_or(1.0 / 60.0);
                    let wind = args.get("wind").and_then(|v| v.as_f64()).unwrap_or(0.0);
                    let forces = if wind.abs() > 0.0 { vec![ForceField::Wind { direction: [0.0, 1.0, 0.0], strength: wind }] } else { vec![] };
                    match engine.scene.find_by_name_mut(&o) {
                        Some(obj) => {
                            let mut sim = ClothSimulation::from_mesh(obj.source_mesh.clone(), [0, 1], 0.0);
                            for _ in 0..steps { sim.step(dt, &forces, None); }
                            let diag = sim.validate();
                            obj.source_mesh = sim.mesh;
                            engine.scene.bump_revision(format!("cloth_sim '{o}' steps={steps}"));
                            Ok(json!({ "object": o, "diagnostics": diag, "backend": "rust_native" }))
                        }
                        None => Err(AetherError::NotFound(format!("Object '{o}'"))),
                    }
                }
                Err(e) => Err(e),
            }
        }
        "simulation.run_smoke" => {
            let steps = args.get("steps").and_then(|v| v.as_u64()).unwrap_or(5) as usize;
            let mut g = SmokeGrid::new(10, 10, 14, 0.25);
            g.inject_source(5, 5, 2, 1.0, 5.0, [0.0, 0.0, 0.0]);
            for _ in 0..steps { g.step(0.1, 1.0, 0.05); }
            Ok(json!({ "steps": steps, "total_mass": g.total_mass(), "has_invalid_values": g.has_invalid_values(), "backend": "rust_native" }))
        }
        "render.passes" => {
            let width = (args.get("width").and_then(|v| v.as_u64()).unwrap_or(64) as u32).min(512);
            let height = (args.get("height").and_then(|v| v.as_u64()).unwrap_or(48) as u32).min(512);
            let ao_s = args.get("ao_samples").and_then(|v| v.as_u64()).unwrap_or(4) as u32;
            let mut cam = Camera::default();
            if let Some(p) = opt_v3(args, "camera_position") { cam.position = p; }
            if let Some(t) = opt_v3(args, "camera_target") { cam.target = t; }
            let objs: Vec<RenderObject> = engine.scene.objects.values().enumerate().map(|(i, o)| {
                let (m, _) = o.evaluate_world_mesh();
                let mut ro = RenderObject::new(o.id, &o.name, m, i as u32, PrincipledBsdf::default());
                if let Some(pat) = args.get("shader_pattern").and_then(|v| v.as_str()) {
                    let node = match pat.to_ascii_lowercase().as_str() {
                        "noise" => ShaderPattern::Noise { scale: 2.0, color_a: [0.15, 0.2, 0.3], color_b: [0.85, 0.75, 0.6] },
                        "voronoi" => ShaderPattern::Voronoi { scale: 2.0, color_a: [0.05, 0.1, 0.2], color_b: [0.9, 0.6, 0.2] },
                        _ => ShaderPattern::Checker { scale: 2.0, color_a: [0.15, 0.15, 0.15], color_b: [0.9, 0.9, 0.9] },
                    };
                    ro = ro.with_shader(ProceduralMaterial { bsdf: PrincipledBsdf::default(), albedo_node: node, roughness_scale: Some(1.5) });
                }
                ro
            }).collect();
            let lights = vec![Light { name: "Key".into(), position: [4.0, -4.0, 6.0], color: [1.0, 0.98, 0.95], energy: 900.0, kind: LightKind::Point }];
            let buf = render_multipass(&objs, &lights, &cam, width, height, ao_s);
            let vis: serde_json::Map<String, Value> = objs.iter().map(|o| (o.name.clone(), json!(buf.visible_fraction(o.id)))).collect();
            let saved_ppm = if let Some(p) = args.get("save_ppm").and_then(|v| v.as_str()) {
                let pb = PathBuf::from(p);
                if let Some(par) = pb.parent() { let _ = fs::create_dir_all(par); }
                let _ = fs::write(&pb, buf.to_ppm_p6(0.0));
                Some(p.to_string())
            } else { None };
            Ok(json!({ "width": width, "height": height, "passes": ["rgb","depth","world_pos","normals","object_id","material_id","albedo","roughness","metallic","ao","curvature"], "visibility_by_object": vis, "saved_ppm": saved_ppm, "backend": "rust_native" }))
        }
        "render.pick_pixel" => {
            let x = args.get("x").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let y = args.get("y").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let width = args.get("width").and_then(|v| v.as_u64()).unwrap_or(64) as u32;
            let height = args.get("height").and_then(|v| v.as_u64()).unwrap_or(48) as u32;
            let cam = Camera::default();
            let objs: Vec<RenderObject> = engine.scene.objects.values().enumerate().map(|(i, o)| {
                let (m, _) = o.evaluate_world_mesh();
                let mut ro = RenderObject::new(o.id, &o.name, m, i as u32, PrincipledBsdf::default());
                if let Some(pat) = args.get("shader_pattern").and_then(|v| v.as_str()) {
                    let node = match pat.to_ascii_lowercase().as_str() {
                        "noise" => ShaderPattern::Noise { scale: 2.0, color_a: [0.15, 0.2, 0.3], color_b: [0.85, 0.75, 0.6] },
                        "voronoi" => ShaderPattern::Voronoi { scale: 2.0, color_a: [0.05, 0.1, 0.2], color_b: [0.9, 0.6, 0.2] },
                        _ => ShaderPattern::Checker { scale: 2.0, color_a: [0.15, 0.15, 0.15], color_b: [0.9, 0.9, 0.9] },
                    };
                    ro = ro.with_shader(ProceduralMaterial { bsdf: PrincipledBsdf::default(), albedo_node: node, roughness_scale: Some(1.5) });
                }
                ro
            }).collect();
            let hit = pick_pixel(&objs, &cam, x, y, width, height);
            Ok(json!({ "hit": hit, "backend": "rust_native" }))
        }
        "cinematics.analyze_framing" => {
            match req_s(args, "object") {
                Ok(o) => match engine.scene.find_by_name(&o) {
                    Some(obj) => {
                        let cam_a = Camera::default();
                        let objs: Vec<RenderObject> = engine.scene.objects.values().enumerate().map(|(i, x)| {
                            RenderObject::new(x.id, &x.name, x.evaluate_world_mesh().0, i as u32, PrincipledBsdf::default())
                        }).collect();
                        let buf = render_multipass(&objs, &[], &cam_a, 64, 48, 0);
                        let (wm, _) = obj.evaluate_world_mesh();
                        let center = wm.bounds().center().to_array();
                        let m = analyze_subject_framing(&buf, &cam_a, obj.id, center);
                        let cont_deg = opt_v3(args, "next_camera_position").map(|p| {
                            let cam_b = Camera { position: p, ..cam_a.clone() };
                            check_axis_continuity(&cam_a, &cam_b, center)
                        });
                        Ok(json!({ "framing": m, "axis_delta_deg": cont_deg, "backend": "rust_native" }))
                    }
                    None => Err(AetherError::NotFound(format!("Object '{o}'"))),
                },
                Err(e) => Err(e),
            }
        }
        "compositor.bloom_preview" => {
            let mut img = ImageBuffer::solid(16, 16, [0.1, 0.1, 0.1, 1.0]);
            img.pixels[136] = [8.0, 4.0, 1.0, 1.0];
            let out = img.glare_bloom(1.0, 1, 0.5);
            Ok(json!({ "center_pixel": out.pixels[136], "neighbor_pixel": out.pixels[135], "backend": "rust_native" }))
        }
        "audio.lipsync_rms" => {
            let fps = args.get("fps").and_then(|v| v.as_f64()).unwrap_or(24.0);
            let dur = args.get("duration_s").and_then(|v| v.as_f64()).unwrap_or(0.5) as f32;
            let buf = AudioBuffer::sine_wave(48000, 440.0, dur, 0.7);
            let f_end = (dur as f64 * fps).round() as i32;
            let curve = buf.lipsync_rms_per_frame(fps, 1, f_end.max(1));
            Ok(json!({ "sample_rate": 48000, "frames": curve.len(), "rms_curve": curve, "backend": "rust_native" }))
        }
        "python.parse_safe_bpy" => {
            match req_s(args, "script") {
                Ok(s) => parse_safe_bpy_script(&s).map(|cmds| {
                    json!({ "parsed_commands": cmds, "executed": false, "note": "Safe AST parser only; arbitrary Python execution is disabled by default." })
                }),
                Err(e) => Err(e),
            }
        }
        "depsgraph.inspect" => {
            let mut dg = Depsgraph::default();
            for o in engine.scene.objects.values() {
                let g = DegNodeKey { object_name: o.name.clone(), component: DegComponent::Geometry };
                let m = DegNodeKey { object_name: o.name.clone(), component: DegComponent::Modifiers };
                let b = DegNodeKey { object_name: o.name.clone(), component: DegComponent::Bvh };
                dg.add_relation(g, m.clone());
                dg.add_relation(m, b);
            }
            dg.dirty_eval_order().map(|order| json!({ "node_count": dg.nodes.len(), "eval_order": order, "backend": "rust_native" }))
        }
        "sequencer.preview_cuts" => {
            let mut tl = SequenceTimeline::new(engine.scene.fps);
            tl.add_strip(Strip { name: "MainScene".into(), kind: StripKind::Scene, channel: 1, frame_start: 1, frame_duration: 120, opacity: 1.0, source_ref: engine.scene.name.clone(), muted: false, locked: false });
            Ok(json!({ "fps": tl.fps, "duration_frames": tl.total_duration_frames(), "cuts": tl.cut_frames(), "backend": "rust_native" }))
        }
        "goal.solve_clearance" => {
            match (req_s(args, "movable"), req_s(args, "fixed")) {
                (Ok(mov), Ok(fix)) => {
                    let min_mm = args.get("min_clearance_mm").and_then(|v| v.as_f64()).unwrap_or(3.0);
                    let max_mm = args.get("max_clearance_mm").and_then(|v| v.as_f64()).unwrap_or(12.0);
                    let axis = opt_v3(args, "axis").unwrap_or([1.0, 0.0, 0.0]);
                    if !min_mm.is_finite() || !max_mm.is_finite() || min_mm < 0.0 || min_mm > max_mm {
                        return Some(Err(AetherError::InvalidInput("Invalid clearance target range".into())));
                    }
                    let snap = engine.scene.clone();
                    match engine.scene.resolve_minimum_clearance(&mov, &fix, min_mm / 1000.0, axis, 32) {
                        Ok((iters, dist_m)) => {
                            let dist_mm = dist_m * 1000.0;
                            let hard_ok = dist_mm + 1e-6 >= min_mm && dist_mm <= max_mm + 1e-6;
                            if !hard_ok {
                                // Check whether constraint range is incompatible after min-clearance resolution
                                engine.scene = snap;
                                return Some(Ok(json!({ "status": "ROLLED_BACK_MAX_EXCEEDED", "achieved_mm": dist_mm, "target_range_mm": [min_mm, max_mm], "iterations": iters })));
                            }
                            // Verify the actual parent-aware evaluated representation,
                            // not a detached mesh's local transform. Restore the entire scene
                            // if any postcondition query or intersection gate fails.
                            let check = (|| -> Result<bool, AetherError> {
                                let a = engine.scene.find_by_name(&mov).ok_or_else(|| AetherError::NotFound(mov.clone()))?.id;
                                let b = engine.scene.find_by_name(&fix).ok_or_else(|| AetherError::NotFound(fix.clone()))?.id;
                                let m_a = engine.scene.evaluate_object_world_mesh(a)?.0;
                                let m_b = engine.scene.evaluate_object_world_mesh(b)?.0;
                                Ok(Bvh::from_mesh(&m_a).intersections_with(&Bvh::from_mesh(&m_b), 0.0, 1).intersecting)
                            })();
                            match check {
                                Err(e) => { engine.scene = snap; Err(e) }
                                Ok(true) => {
                                    engine.scene = snap;
                                    Ok(json!({ "status": "ROLLED_BACK_INTERSECTION", "achieved_mm": dist_mm, "target_range_mm": [min_mm, max_mm], "iterations": iters }))
                                }
                                Ok(false) => Ok(json!({ "status": "SATISFIED", "iterations": iters, "achieved_clearance_mm": dist_mm, "unintended_intersections": 0, "target_range_mm": [min_mm, max_mm], "backend": "rust_native" })),
                            }
                        }
                        Err(e) => {
                            engine.scene = snap;
                            Err(e)
                        }
                    }
                }
                _ => Err(AetherError::InvalidInput("Require movable and fixed".into())),
            }
        }
        _ => return None,
    };
    Some(res)
}

pub fn extended_tool_specs() -> Vec<crate::ToolSpec> {
    let t = |name: &str, domain: &str, desc: &str, schema: Value| crate::ToolSpec {
        name: name.into(), domain: domain.into(), description: desc.into(), backend: "rust_native".into(), input_schema: schema,
    };
    vec![
        t("io.export_glb", "IO", "Export mesh to binary glTF 2.0 (.glb) with normals and indices.", json!({"type":"object","required":["object","path"],"properties":{"object":{"type":"string"},"path":{"type":"string"}}})),
        t("io.export_usda", "IO", "Export mesh to ASCII USD (.usda 1.0, Z-up) compatible with Blender wm.usd_import.", json!({"type":"object","required":["object","path"],"properties":{"object":{"type":"string"},"path":{"type":"string"}}})),
        t("io.import_usda", "IO", "Import ASCII USD (.usda 1.0) mesh into the current scene.", json!({"type":"object","required":["path"],"properties":{"path":{"type":"string"},"name":{"type":"string"}}})),
        t("io.import_alembic", "IO", "Import Alembic Ogawa (.abc) PolyMesh directly into the current scene in pure Rust.", json!({"type":"object","required":["path"],"properties":{"path":{"type":"string"},"name":{"type":"string"}}})),
        t("io.export_alembic", "IO", "Export mesh to binary Alembic Ogawa (.abc) verified by Blender 5.2.2 LTS wm.alembic_import.", json!({"type":"object","required":["object","path"],"properties":{"object":{"type":"string"},"path":{"type":"string"}}})),
        t("io.export_exr", "IO", "Render scene and export linear HDR float32 uncompressed OpenEXR v2 (.exr).", json!({"type":"object","required":["path"],"properties":{"path":{"type":"string"},"width":{"type":"integer"},"height":{"type":"integer"}}})),
        t("io.export_exr_rle", "IO", "Render scene and export RLE-compressed (compression=1) linear HDR float32 OpenEXR v2 (.exr).", json!({"type":"object","required":["path"],"properties":{"path":{"type":"string"},"width":{"type":"integer"},"height":{"type":"integer"}}})),
        t("io.export_exr_zip", "IO", "Render scene and export ZIP-compressed (compression=3, RFC 1951 LZ77+Fixed Huffman) linear HDR float32 OpenEXR v2 (.exr).", json!({"type":"object","required":["path"],"properties":{"path":{"type":"string"},"width":{"type":"integer"},"height":{"type":"integer"}}})),
        t("io.export_exr_f16", "IO", "Render scene and export RGBA half-float (f16) OpenEXR v2 with exact object alpha mask.", json!({"type":"object","required":["path"],"properties":{"path":{"type":"string"},"width":{"type":"integer"},"height":{"type":"integer"}}})),
        t("io.export_scene_usda", "IO", "Export full multi-object scene to ASCII USD (.usda 1.0, Z-up).", json!({"type":"object","required":["path"],"properties":{"path":{"type":"string"}}})),
        t("io.export_scene_glb", "IO", "Export full multi-object scene to binary glTF 2.0 (.glb).", json!({"type":"object","required":["path"],"properties":{"path":{"type":"string"}}})),
        t("io.export_fbx", "IO", "Export full scene to ASCII FBX 7.4 (.fbx).", json!({"type":"object","required":["path"],"properties":{"path":{"type":"string"}}})),
        t("io.export_fbx_binary", "IO", "Export full scene to binary Autodesk FBX 7.4 (.fbx) verified with Blender 5.2.2 LTS import_scene.fbx.", json!({"type":"object","required":["path"],"properties":{"path":{"type":"string"}}})),
        t("io.import_fbx", "IO", "Import uncompressed Autodesk FBX 7.4/7.5 binary meshes into the current scene.", json!({"type":"object","required":["path"],"properties":{"path":{"type":"string"}}})),
        t("io.export_blend_mods", "IO", "Write Blender 5.2.2 LTS Zstd .blend with live Object.modifiers stack (BevelModifierData + SubsurfModifierData).", json!({"type":"object","required":["object","path"],"properties":{"object":{"type":"string"},"path":{"type":"string"},"bevel_width":{"type":"number"},"bevel_segments":{"type":"integer"},"subsurf_levels":{"type":"integer"}}})),
        t("io.export_glb_pbr_anim", "IO", "Export scene to binary glTF 2.0 (.glb) with PBR metallic-roughness materials verified by Blender 5.2.2 LTS.", json!({"type":"object","required":["path"],"properties":{"path":{"type":"string"},"base_color":{"type":"array"},"metallic":{"type":"number"},"roughness":{"type":"number"}}})),
        t("io.export_textured_glb", "IO", "Export mesh to binary glTF 2.0 (.glb) with TEXCOORD_0 and embedded lossless PNG baseColorTexture.", json!({"type":"object","required":["object","path"],"properties":{"object":{"type":"string"},"path":{"type":"string"}}})),
        t("io.export_skinned_glb", "IO", "Export rigged mesh to binary glTF 2.0 (.glb) with 2-bone armature, JOINTS_0/WEIGHTS_0, inverseBindMatrices, and AetherRigAnim rotation keyframes.", json!({"type":"object","required":["object","path"],"properties":{"object":{"type":"string"},"path":{"type":"string"},"bend_angle_rad":{"type":"number"}}})),
        t("io.export_blend_rig", "IO", "Write Blender 5.2.2 LTS Zstd .blend containing a custom named Armature, Bone hierarchy, and bAction datablock.", json!({"type":"object","required":["path"],"properties":{"path":{"type":"string"},"armature_name":{"type":"string"},"action_name":{"type":"string"},"compress_zstd":{"type":"boolean"}}})),
        t("io.export_blend_anim", "IO", "Write Blender 5.2.2 LTS Zstd .blend containing live layered/slotted bAction + FCurve + BezTriple keyframes.", json!({"type":"object","required":["path"],"properties":{"path":{"type":"string"},"action_name":{"type":"string"},"compress_zstd":{"type":"boolean"}}})),
        t("io.export_usda_materials", "IO", "Export scene to ASCII USD (.usda 1.0) with UsdPreviewSurface PBR materials verified by Blender 5.2.2 LTS.", json!({"type":"object","required":["path"],"properties":{"path":{"type":"string"},"base_color":{"type":"array"},"metallic":{"type":"number"},"roughness":{"type":"number"}}})),
        t("render.workbench_wireframe", "RENDER", "Render CPU Workbench wireframe framebuffer via Bresenham edge projection.", json!({"type":"object","properties":{"width":{"type":"integer"},"height":{"type":"integer"}}})),
        t("io.export_exr_multilayer", "IO", "Render scene and export multi-layer AOV OpenEXR v2 (beauty/depth/normal) verified with Blender 5.2.2 LTS Compositor.", json!({"type":"object","required":["path"],"properties":{"path":{"type":"string"},"width":{"type":"integer"},"height":{"type":"integer"}}})),
        t("io.export_blend_multi", "IO", "Write full multi-object Blender 5.2.2 LTS .blend file (CollectionObject + optional RFC 8878 Zstd).", json!({"type":"object","required":["path"],"properties":{"path":{"type":"string"},"compress_zstd":{"type":"boolean"}}})),
        t("rna.stats", "RNA", "Return counts over all 4,012 auto-generated Blender 5.2.2 LTS RNA structs.", json!({"type":"object","properties":{}})),
        t("rna.search", "RNA", "Search all 4,012 Blender 5.2.2 LTS RNA structs by identifier or description.", json!({"type":"object","properties":{"query":{"type":"string"},"limit":{"type":"integer"}}})),
        t("rna.describe", "RNA", "Inspect RNA struct metadata, inheritance chain, and direct subtypes.", json!({"type":"object","required":["identifier"],"properties":{"identifier":{"type":"string"}}})),
        t("rna.properties", "RNA", "Return typed Blender 5.2.2 LTS RNA property schemas (type, readonly, min, max, default, enum_items) for a core struct.", json!({"type":"object","required":["struct_id"],"properties":{"struct_id":{"type":"string"}}})),
        t("rna.validate_property", "RNA", "Validate a numeric or enum property value against Blender 5.2.2 LTS RNA hard_min/hard_max/enum_items constraints.", json!({"type":"object","required":["struct_id","property"],"properties":{"struct_id":{"type":"string"},"property":{"type":"string"},"number":{"type":"number"},"enum_item":{"type":"string"}}})),
        t("material.eval_shader", "MATERIALS", "Evaluate procedural ShaderPattern (checker/noise/voronoi) at a world position.", json!({"type":"object","properties":{"pattern":{"type":"string"},"scale":{"type":"number"},"position":{"type":"array"}}})),
        t("rig.apply_constraint", "RIGGING", "Checked one-shot unparented world positive TRS transform from explicit constraint kind/target. No persistent Blender stack, arbitrary parent spaces or implicit Floor fallback.", json!({
            "type":"object","required":["object","kind"],"properties":{
                "object":{"type":"string"},
                "kind":{"enum":["TRACK_TO","COPY_LOCATION","COPY_SCALE","COPY_ROTATION","LIMIT_LOCATION","LIMIT_SCALE","LIMIT_DISTANCE","FLOOR"]},
                "target_location":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"number"}},"target_object":{"type":"string"},
                "target_rotation_euler":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"number"}},
                "target_scale":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"number"}},
                "track_axis":{"enum":["TRACK_X","TRACK_Y","TRACK_Z","TRACK_NEGATIVE_X","TRACK_NEGATIVE_Y","TRACK_NEGATIVE_Z"]},
                "up_axis":{"enum":["UP_X","UP_Y","UP_Z"]},"use_target_z":{"type":"boolean"},
                "axes":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"boolean"}},
                "invert":{"type":"array","minItems":3,"maxItems":3,"items":{"type":"boolean"}},
                "use_offset":{"type":"boolean"},"use_add":{"type":"boolean"},"use_make_uniform":{"type":"boolean"},"power":{"type":"number"},
                "euler_order":{"enum":["XYZ","XZY","YXZ","YZX","ZXY","ZYX"]},
                "mix_mode":{"enum":["REPLACE","ADD","BEFORE","AFTER","OFFSET"]},
                "min":{"type":"array","minItems":3,"maxItems":3,"items":{"type":["number","null"]}},
                "max":{"type":"array","minItems":3,"maxItems":3,"items":{"type":["number","null"]}},
                "distance":{"type":"number","minimum":0},"limit_mode":{"enum":["LIMITDIST_INSIDE","LIMITDIST_OUTSIDE","LIMITDIST_ONSURFACE"]},
                "height_z":{"type":"number"},"offset":{"type":"number"},"influence":{"type":"number","minimum":0,"maximum":1}
            }})),
        t("rig.eval_driver", "RIGGING", "Evaluate safe arithmetic rigging driver expression (zero eval).", json!({"type":"object","required":["expression"],"properties":{"expression":{"type":"string"},"vars":{"type":"object"}}})),
        t("modifier.boolean", "MODIFIERS", "Execute pure-Rust BSP CSG Boolean (UNION/DIFFERENCE/INTERSECTION).", json!({"type":"object","required":["object_a","object_b","operation"],"properties":{"object_a":{"type":"string"},"object_b":{"type":"string"},"operation":{"type":"string"},"output_name":{"type":"string"}}})),
        t("modifier.shrinkwrap", "MODIFIERS", "Shrinkwrap object vertices onto nearest surface point of target.", json!({"type":"object","required":["object","target"],"properties":{"object":{"type":"string"},"target":{"type":"string"},"offset":{"type":"number"}}})),
        t("rig.validate_ik", "RIGGING", "Run FABRIK IK solver on articulated chain and return residual error.", json!({"type":"object","properties":{"target":{"type":"array","items":{"type":"number"}}}})),
        t("character.check_deformation", "CHARACTER", "Run Dual Quaternion Skinning pose test and report volume/stretch diagnostics.", json!({"type":"object","required":["object"],"properties":{"object":{"type":"string"},"bend_angle_rad":{"type":"number"}}})),
        t("sculpt.stroke", "SCULPT", "Apply Draw/Inflate/Smooth/Grab/Flatten/Mask sculpt stroke with falloff & symmetry.", json!({"type":"object","required":["object"],"properties":{"object":{"type":"string"},"brush":{"type":"string"},"center":{"type":"array"},"delta":{"type":"array"},"radius":{"type":"number"},"strength":{"type":"number"},"symmetry_x":{"type":"boolean"}}})),
        t("volume.bake_sdf", "VOLUMES", "Bake mesh into sparse 3D SDF grid with explicit sign certainty.", json!({"type":"object","required":["object"],"properties":{"object":{"type":"string"},"voxel_size":{"type":"number"}}})),
        t("simulation.run_cloth", "SIMULATION", "Step XPBD cloth solver on mesh with gravity/wind and validate stability.", json!({"type":"object","required":["object"],"properties":{"object":{"type":"string"},"steps":{"type":"integer"},"dt":{"type":"number"},"wind":{"type":"number"}}})),
        t("simulation.run_smoke", "SIMULATION", "Step 3D Eulerian smoke/fire grid with buoyancy and check NaN safety.", json!({"type":"object","properties":{"steps":{"type":"integer"}}})),
        t("render.passes", "RENDER", "Render analytical multi-pass buffers (RGB, Depth, Normals, ObjectId, AO, Curvature) and optional PPM.", json!({"type":"object","properties":{"width":{"type":"integer"},"height":{"type":"integer"},"ao_samples":{"type":"integer"},"camera_position":{"type":"array"},"camera_target":{"type":"array"},"save_ppm":{"type":"string"}}})),
        t("render.pick_pixel", "RENDER", "Pick exact ObjectId, face index, and world point from camera pixel.", json!({"type":"object","required":["x","y"],"properties":{"x":{"type":"integer"},"y":{"type":"integer"},"width":{"type":"integer"},"height":{"type":"integer"}}})),
        t("cinematics.analyze_framing", "CINEMATICS", "Measure projected visibility, headroom, rule-of-thirds offset, and shot continuity angle.", json!({"type":"object","required":["object"],"properties":{"object":{"type":"string"},"next_camera_position":{"type":"array"}}})),
        t("compositor.bloom_preview", "COMPOSITOR", "Run linear HDR glare/bloom compositor test.", json!({"type":"object","properties":{}})),
        t("audio.lipsync_rms", "AUDIO", "Extract per-frame RMS lip-sync curve from procedural PCM audio.", json!({"type":"object","properties":{"fps":{"type":"number"},"duration_s":{"type":"number"}}})),
        t("python.parse_safe_bpy", "COMPAT", "Parse restricted bpy.ops calls into typed commands (zero arbitrary code execution).", json!({"type":"object","required":["script"],"properties":{"script":{"type":"string"}}})),
        t("depsgraph.inspect", "SCENE", "Build incremental dependency graph for current scene and return topological evaluation order.", json!({"type":"object","properties":{}})),
        t("sequencer.preview_cuts", "SEQUENCER", "Evaluate VSE sequence timeline duration and cut frame markers.", json!({"type":"object","properties":{}})),
        t("goal.solve_clearance", "GOALS", "Bounded constraint solver enforcing [min_clearance_mm, max_clearance_mm] with auto-rollback.", json!({"type":"object","required":["movable","fixed"],"properties":{"movable":{"type":"string"},"fixed":{"type":"string"},"min_clearance_mm":{"type":"number"},"max_clearance_mm":{"type":"number"},"axis":{"type":"array"}}})),
    ]
}

fn req_s(args: &Value, k: &str) -> Result<String, AetherError> {
    args.get(k).and_then(|v| v.as_str()).map(String::from).ok_or_else(|| AetherError::InvalidInput(format!("Missing '{k}'")))
}

fn opt_v3(args: &Value, k: &str) -> Option<[f64; 3]> {
    let a = args.get(k)?.as_array()?;
    Some([a.first()?.as_f64()?, a.get(1)?.as_f64()?, a.get(2)?.as_f64()?])
}
