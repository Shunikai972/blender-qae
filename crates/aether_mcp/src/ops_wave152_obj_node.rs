//! Wave 152 pure-Rust engine-backed `object.*` (`24`) and `node.*` (`19`) operators.

use crate::AetherEngine;
use aether_core::AetherError;
use aether_nodes::NodeTree;
use serde_json::{json, Value};
use std::collections::BTreeSet;

fn opt_str<'a>(p: &'a Value, k: &str) -> Option<&'a str> {
    p.get(k).and_then(|v| v.as_str())
}

pub fn execute_obj_node(engine: &mut AetherEngine, idname: &str, params: &Value) -> Result<Value, AetherError> {
    if idname.starts_with("object.") {
        let obj_n = opt_str(params, "object").unwrap_or("Cube").to_owned();
        match idname {
            "object.light_linking_receiver_collection_new" => {
                let cname = opt_str(params, "name").unwrap_or("LightReceivers").to_owned();
                engine.w152.light_receivers.entry(obj_n.clone()).or_default().insert(cname.clone());
                Ok(json!({ "op": idname, "light": obj_n, "collection": cname, "backend": "rust_native" }))
            }
            "object.light_linking_blocker_collection_new" => {
                let cname = opt_str(params, "name").unwrap_or("LightBlockers").to_owned();
                engine.w152.light_blockers.entry(obj_n.clone()).or_default().insert(cname.clone());
                Ok(json!({ "op": idname, "light": obj_n, "collection": cname, "backend": "rust_native" }))
            }
            "object.light_linking_receivers_link" => {
                let tgt = opt_str(params, "target").ok_or_else(|| AetherError::InvalidInput("requires 'target'".into()))?;
                engine.w152.light_receivers.entry(obj_n.clone()).or_default().insert(tgt.into());
                Ok(json!({ "op": idname, "light": obj_n, "count": engine.w152.light_receivers[&obj_n].len(), "backend": "rust_native" }))
            }
            "object.light_linking_blockers_link" => {
                let tgt = opt_str(params, "target").ok_or_else(|| AetherError::InvalidInput("requires 'target'".into()))?;
                engine.w152.light_blockers.entry(obj_n.clone()).or_default().insert(tgt.into());
                Ok(json!({ "op": idname, "light": obj_n, "count": engine.w152.light_blockers[&obj_n].len(), "backend": "rust_native" }))
            }
            "object.light_linking_receivers_select" => {
                let list: Vec<String> = engine.w152.light_receivers.get(&obj_n).cloned().unwrap_or_default().into_iter().collect();
                engine.w152.selected_objects = list.iter().cloned().collect();
                Ok(json!({ "op": idname, "selected": list, "backend": "rust_native" }))
            }
            "object.light_linking_blockers_select" => {
                let list: Vec<String> = engine.w152.light_blockers.get(&obj_n).cloned().unwrap_or_default().into_iter().collect();
                engine.w152.selected_objects = list.iter().cloned().collect();
                Ok(json!({ "op": idname, "selected": list, "backend": "rust_native" }))
            }
            "object.light_linking_unlink_from_collection" => {
                let tgt = opt_str(params, "target").ok_or_else(|| AetherError::InvalidInput("requires 'target'".into()))?;
                let r1 = engine.w152.light_receivers.get_mut(&obj_n).is_some_and(|s| s.remove(tgt));
                let r2 = engine.w152.light_blockers.get_mut(&obj_n).is_some_and(|s| s.remove(tgt));
                Ok(json!({ "op": idname, "removed": r1 || r2, "backend": "rust_native" }))
            }
            "object.geometry_nodes_input_attribute_toggle" => {
                let key = format!("{obj_n}:{}", opt_str(params, "name").unwrap_or("Input_0"));
                let cur = engine.w152.gn_input_attrs.get(&key).copied().unwrap_or(false);
                engine.w152.gn_input_attrs.insert(key.clone(), !cur);
                Ok(json!({ "op": idname, "input": key, "use_attribute": !cur, "backend": "rust_native" }))
            }
            "object.geometry_node_tree_copy_assign" => {
                let src = opt_str(params, "tree").or_else(|| engine.node_trees.keys().next().map(String::as_str))
                    .ok_or_else(|| AetherError::NotFound("No node tree to copy".into()))?.to_owned();
                let tree = engine.node_trees.get(&src).ok_or_else(|| AetherError::NotFound(src.clone()))?.clone();
                let dst = format!("{src}_{obj_n}");
                engine.node_trees.insert(dst.clone(), tree);
                Ok(json!({ "op": idname, "source": src, "copy": dst, "backend": "rust_native" }))
            }
            "object.geometry_node_bake_single" | "object.simulation_nodes_cache_bake" => {
                let end = params.get("frame_end").and_then(|v| v.as_i64()).unwrap_or(engine.scene.frame as i64);
                engine.w152.gn_bakes.insert(obj_n.clone(), end);
                Ok(json!({ "op": idname, "object": obj_n, "baked_to_frame": end, "packed": false, "backend": "rust_native" }))
            }
            "object.simulation_nodes_cache_calculate_to_frame" => {
                let f = params.get("frame").and_then(|v| v.as_i64()).unwrap_or(engine.scene.frame as i64);
                engine.w152.gn_bakes.insert(obj_n.clone(), f);
                Ok(json!({ "op": idname, "object": obj_n, "calculated_to_frame": f, "backend": "rust_native" }))
            }
            "object.geometry_node_bake_delete_single" => {
                let had = engine.w152.gn_bakes.remove(&obj_n).is_some();
                engine.w152.gn_packed_bakes.remove(&obj_n);
                Ok(json!({ "op": idname, "deleted": had, "backend": "rust_native" }))
            }
            "object.geometry_node_bake_pack_single" => {
                if !engine.w152.gn_bakes.contains_key(&obj_n) {
                    return Err(AetherError::NotFound(format!("No bake cache for '{obj_n}'")));
                }
                engine.w152.gn_packed_bakes.insert(obj_n.clone());
                Ok(json!({ "op": idname, "object": obj_n, "packed": true, "backend": "rust_native" }))
            }
            "object.geometry_node_bake_unpack_single" => {
                let unpacked = engine.w152.gn_packed_bakes.remove(&obj_n);
                Ok(json!({ "op": idname, "object": obj_n, "unpacked": unpacked, "backend": "rust_native" }))
            }
            "object.make_override_library" => {
                let obj = engine.scene.find_by_name(&obj_n).ok_or_else(|| AetherError::NotFound(obj_n.clone()))?;
                let loc = obj.transform.location;
                engine.w152.overrides.insert(obj_n.clone(), loc);
                Ok(json!({ "op": idname, "object": obj_n, "override_active": true, "backend": "rust_native" }))
            }
            "object.reset_override_library" => {
                let rest = engine.w152.overrides.get(&obj_n).copied()
                    .ok_or_else(|| AetherError::NotFound(format!("No library override on '{obj_n}'")))?;
                let obj = engine.scene.find_by_name_mut(&obj_n).ok_or_else(|| AetherError::NotFound(obj_n.clone()))?;
                obj.transform.location = rest;
                Ok(json!({ "op": idname, "object": obj_n, "location": rest, "backend": "rust_native" }))
            }
            "object.clear_override_library" => {
                let had = engine.w152.overrides.remove(&obj_n).is_some();
                Ok(json!({ "op": idname, "object": obj_n, "cleared": had, "backend": "rust_native" }))
            }
            "object.shape_key_retime" => {
                let obj = engine.scene.find_by_name(&obj_n).ok_or_else(|| AetherError::NotFound(obj_n.clone()))?;
                let count = obj.source_mesh.shape_keys.len();
                let step = params.get("step").and_then(|v| v.as_f64()).unwrap_or(10.0);
                let eval_times: Vec<f64> = (0..count).map(|i| i as f64 * step).collect();
                engine.w152.shape_key_times.insert(obj_n.clone(), eval_times.clone());
                Ok(json!({ "op": idname, "object": obj_n, "eval_times": eval_times, "backend": "rust_native" }))
            }
            "object.grease_pencil_time_modifier_segment_add" => {
                engine.w152.gp_time_segments.push((1, 10));
                Ok(json!({ "op": idname, "segments": engine.w152.gp_time_segments.len(), "backend": "rust_native" }))
            }
            "object.grease_pencil_time_modifier_segment_remove" => {
                let r = engine.w152.gp_time_segments.pop();
                Ok(json!({ "op": idname, "removed": r, "segments": engine.w152.gp_time_segments.len(), "backend": "rust_native" }))
            }
            "object.grease_pencil_time_modifier_segment_move" => {
                if engine.w152.gp_time_segments.len() >= 2 {
                    engine.w152.gp_time_segments.swap(0, 1);
                }
                Ok(json!({ "op": idname, "segments": engine.w152.gp_time_segments.len(), "backend": "rust_native" }))
            }
            "object.select_more" => {
                let parent_ids: BTreeSet<_> = engine.scene.objects.values()
                    .filter(|o| engine.w152.selected_objects.contains(&o.name) || o.name == obj_n)
                    .map(|o| o.id).collect();
                let mut added = 0usize;
                for o in engine.scene.objects.values() {
                    if o.parent.is_some_and(|p| parent_ids.contains(&p)) && engine.w152.selected_objects.insert(o.name.clone()) {
                        added += 1;
                    }
                }
                Ok(json!({ "op": idname, "added": added, "selected": engine.w152.selected_objects.len(), "backend": "rust_native" }))
            }
            "object.select_less" => {
                let parents: BTreeSet<_> = engine.scene.objects.values()
                    .filter(|o| engine.w152.selected_objects.contains(&o.name))
                    .filter_map(|o| o.parent).collect();
                let before = engine.w152.selected_objects.len();
                let leaves: Vec<String> = engine.scene.objects.values()
                    .filter(|o| engine.w152.selected_objects.contains(&o.name) && !parents.contains(&o.id))
                    .map(|o| o.name.clone()).collect();
                for l in leaves {
                    engine.w152.selected_objects.remove(&l);
                }
                Ok(json!({ "op": idname, "removed": before - engine.w152.selected_objects.len(), "selected": engine.w152.selected_objects.len(), "backend": "rust_native" }))
            }
            _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
        }
    } else {
        // node.* (19)
        match idname {
            "node.group_edit" => {
                let name = opt_str(params, "tree").unwrap_or("NodeGroup").to_owned();
                engine.node_trees.entry(name.clone()).or_insert_with(|| NodeTree::new(&name, "GeometryNodeTree"));
                engine.w152.node_path_stack.push(name.clone());
                Ok(json!({ "op": idname, "tree": name, "depth": engine.w152.node_path_stack.len(), "backend": "rust_native" }))
            }
            "node.group_enter_exit" => {
                if let Some(name) = opt_str(params, "tree") {
                    engine.w152.node_path_stack.push(name.into());
                } else {
                    engine.w152.node_path_stack.pop();
                }
                Ok(json!({ "op": idname, "depth": engine.w152.node_path_stack.len(), "backend": "rust_native" }))
            }
            "node.tree_path_parent" => {
                let popped = engine.w152.node_path_stack.pop();
                Ok(json!({ "op": idname, "exited": popped, "depth": engine.w152.node_path_stack.len(), "backend": "rust_native" }))
            }
            "node.group_insert" => {
                let name = opt_str(params, "tree").unwrap_or("NodeGroup").to_owned();
                let target = opt_str(params, "node").unwrap_or("selected").to_owned();
                engine.node_trees.entry(name.clone()).or_insert_with(|| NodeTree::new(&name, "GeometryNodeTree"));
                engine.w152.node_group_members.entry(name.clone()).or_default().insert(target);
                Ok(json!({ "op": idname, "group": name, "members": engine.w152.node_group_members[&name].len(), "backend": "rust_native" }))
            }
            "node.group_separate" => {
                let name = opt_str(params, "tree").unwrap_or("NodeGroup").to_owned();
                let removed = if let Some(n) = opt_str(params, "node") {
                    engine.w152.node_group_members.get_mut(&name).is_some_and(|s| s.remove(n))
                } else {
                    engine.w152.node_group_members.remove(&name).is_some()
                };
                Ok(json!({ "op": idname, "separated": removed, "backend": "rust_native" }))
            }
            "node.group_ungroup" => {
                let name = opt_str(params, "tree").unwrap_or("NodeGroup").to_owned();
                let count = engine.w152.node_group_members.remove(&name).map(|s| s.len()).unwrap_or(0);
                let removed_tree = engine.node_trees.remove(&name).is_some();
                Ok(json!({ "op": idname, "ungrouped_members": count, "removed_tree": removed_tree, "backend": "rust_native" }))
            }
            "node.node_color_preset_add" => {
                let preset = opt_str(params, "name").unwrap_or("Default").to_owned();
                let rgb = params.get("color").and_then(|v| v.as_array()).filter(|a| a.len() == 3)
                    .map(|a| [a[0].as_f64().unwrap_or(0.5) as f32, a[1].as_f64().unwrap_or(0.5) as f32, a[2].as_f64().unwrap_or(0.5) as f32])
                    .unwrap_or(engine.w152.node_color);
                engine.w152.node_color_presets.insert(preset.clone(), rgb);
                Ok(json!({ "op": idname, "preset": preset, "color": rgb, "backend": "rust_native" }))
            }
            "node.node_copy_color" => {
                if let Some(arr) = params.get("color").and_then(|v| v.as_array()).filter(|a| a.len() == 3) {
                    engine.w152.node_color = [arr[0].as_f64().unwrap_or(0.5) as f32, arr[1].as_f64().unwrap_or(0.5) as f32, arr[2].as_f64().unwrap_or(0.5) as f32];
                }
                Ok(json!({ "op": idname, "color": engine.w152.node_color, "backend": "rust_native" }))
            }
            "node.parent_set" => {
                let child = opt_str(params, "node").unwrap_or("Node").to_owned();
                let frame = opt_str(params, "parent").unwrap_or("Frame").to_owned();
                engine.w152.node_parents.insert(child.clone(), frame.clone());
                Ok(json!({ "op": idname, "node": child, "parent": frame, "backend": "rust_native" }))
            }
            "node.resize" => {
                let node = opt_str(params, "node").unwrap_or("Node").to_owned();
                let w = params.get("width").and_then(|v| v.as_f64()).unwrap_or(180.0).max(40.0) as f32;
                let h = params.get("height").and_then(|v| v.as_f64()).unwrap_or(120.0).max(40.0) as f32;
                engine.w152.node_sizes.insert(node.clone(), [w, h]);
                Ok(json!({ "op": idname, "node": node, "size": [w, h], "backend": "rust_native" }))
            }
            "node.view_all" | "node.view_selected" => {
                engine.w152.node_view = [0.0, 0.0, 1.0];
                Ok(json!({ "op": idname, "view": engine.w152.node_view, "backend": "rust_native" }))
            }
            "node.viewer_border" => {
                let b = [
                    params.get("xmin").and_then(|v| v.as_f64()).unwrap_or(0.0).clamp(0.0, 1.0) as f32,
                    params.get("ymin").and_then(|v| v.as_f64()).unwrap_or(0.0).clamp(0.0, 1.0) as f32,
                    params.get("xmax").and_then(|v| v.as_f64()).unwrap_or(1.0).clamp(0.0, 1.0) as f32,
                    params.get("ymax").and_then(|v| v.as_f64()).unwrap_or(1.0).clamp(0.0, 1.0) as f32,
                ];
                engine.w152.node_viewer_border = Some(b);
                Ok(json!({ "op": idname, "border": b, "backend": "rust_native" }))
            }
            "node.clear_viewer_border" => {
                engine.w152.node_viewer_border = None;
                Ok(json!({ "op": idname, "border": null, "backend": "rust_native" }))
            }
            "node.shader_script_update" => {
                engine.w151.shader_reloads += 1;
                Ok(json!({ "op": idname, "reloads": engine.w151.shader_reloads, "backend": "rust_native" }))
            }
            "node.sockets_sync" => {
                let total_nodes: usize = engine.node_trees.values().map(|t| t.nodes.len()).sum();
                engine.w152.node_sockets_synced += 1;
                Ok(json!({ "op": idname, "trees": engine.node_trees.len(), "nodes": total_nodes, "backend": "rust_native" }))
            }
            "node.read_viewlayers" => {
                Ok(json!({ "op": idname, "objects": engine.scene.objects.len(), "backend": "rust_native" }))
            }
            "node.render_changed" => {
                engine.w152.node_render_dirty = true;
                Ok(json!({ "op": idname, "dirty": true, "backend": "rust_native" }))
            }
            "node.link_viewer" => {
                engine.w149.viewer_active = true;
                let node = opt_str(params, "node").unwrap_or("Viewer").to_owned();
                engine.w152.node_linked_viewer = Some(node.clone());
                Ok(json!({ "op": idname, "viewer": node, "backend": "rust_native" }))
            }
            _ => Err(AetherError::InvalidInput(format!("No headless implementation: {idname}"))),
        }
    }
}
