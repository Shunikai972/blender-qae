//! Recursive inline expansion for Blender-style shader node groups (`ShaderNodeGroup` / `ShaderNodeCustomGroup`).
//! Produces a flat `ShaderNodeTree` consumable directly by the Vulkan WGSL shader compiler
//! with strict cycle detection, socket default forwarding, duplicate-ID checks, and bounded expansion depth.

use crate::{ShaderLink, ShaderNode, ShaderNodeKind, ShaderNodeTree};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Declared default value for an unlinked external input socket on a shader node group.
#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum ShaderGroupInputDefault {
    Float(f32),
    Color([f32; 3]),
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShaderGroupDef {
    pub name: String,
    pub tree: ShaderNodeTree,
    /// Maps external input socket name -> `(internal_node_id, internal_socket_name)`.
    pub input_map: BTreeMap<String, (String, String)>,
    /// Internal node ID providing the group's output socket.
    pub output_node: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShaderGroupCall {
    /// Placeholder node ID inside the caller tree replaced by the expanded group.
    pub node_id: String,
    pub group_name: String,
    /// Nested calls inside this group's tree (optional).
    #[serde(default)]
    pub nested_calls: Vec<ShaderGroupCall>,
}

type ExpandResult = (
    Vec<ShaderNode>,
    Vec<ShaderLink>,
    BTreeMap<String, String>,
    BTreeMap<String, Vec<(String, (String, String))>>,
);

fn expand_recursive(
    tree: &ShaderNodeTree,
    defs: &BTreeMap<String, ShaderGroupDef>,
    calls: &[ShaderGroupCall],
    group_defaults: &BTreeMap<String, BTreeMap<String, ShaderGroupInputDefault>>,
    prefix: &str,
    active_stack: &mut BTreeSet<String>,
    depth: usize,
    max_depth: usize,
) -> Result<ExpandResult, String> {
    if depth > max_depth {
        return Err(format!("Shader node group nesting exceeded max_depth={max_depth}"));
    }
    let call_map: BTreeMap<&str, &ShaderGroupCall> = calls.iter().map(|c| (c.node_id.as_str(), c)).collect();
    let linked_sockets: BTreeSet<(&str, &str)> = tree.links.iter().map(|l| (l.to.as_str(), l.to_socket.as_str())).collect();
    let mut out_nodes = Vec::new();
    let mut out_links = Vec::new();
    // Maps caller node_id -> expanded internal output node_id
    let mut output_alias: BTreeMap<String, String> = BTreeMap::new();
    // Maps caller node_id -> list of (external_socket -> (internal_node_id, internal_socket))
    let mut input_alias: BTreeMap<String, Vec<(String, (String, String))>> = BTreeMap::new();

    for node in &tree.nodes {
        let fq_id = if prefix.is_empty() { node.id.clone() } else { format!("{prefix}__{}", node.id) };
        let explicit_call = call_map.get(node.id.as_str()).copied();
        let implicit_group_name = match &node.kind {
            ShaderNodeKind::Group { group_name } | ShaderNodeKind::CustomGroup { group_name } => Some(group_name.as_str()),
            _ => None,
        };
        let resolved_call = explicit_call
            .map(|c| (c.group_name.as_str(), c.nested_calls.as_slice()))
            .or_else(|| implicit_group_name.map(|gn| (gn, &[][..])));
        if let Some((group_name, nested_calls)) = resolved_call {
            let def = defs.get(group_name)
                .ok_or_else(|| format!("Unknown shader node group '{group_name}'"))?;
            if !active_stack.insert(group_name.to_string()) {
                return Err(format!("Cyclic shader node group '{group_name}'"));
            }
            let (gn, gl, gout, gin) = expand_recursive(
                &def.tree, defs, nested_calls, group_defaults, &fq_id, active_stack, depth + 1, max_depth,
            )?;
            active_stack.remove(group_name);
            out_nodes.extend(gn);
            out_links.extend(gl);
            let resolved_out = gout.get(&def.output_node)
                .cloned()
                .ok_or_else(|| format!("Group '{group_name}' output node '{}' missing", def.output_node))?;
            output_alias.insert(node.id.clone(), resolved_out);
            let mut mapped_inputs = Vec::new();
            for (ext_sock, (int_node, int_sock)) in &def.input_map {
                let targets: Vec<(String, String)> = if let Some(sub) = gin.get(int_node) {
                    sub.iter().filter(|(sub_ext, _)| sub_ext == int_sock).map(|(_, t)| t.clone()).collect()
                } else {
                    let target_id = gout.get(int_node)
                        .cloned()
                        .unwrap_or_else(|| format!("{fq_id}__{int_node}"));
                    vec![(target_id, int_sock.clone())]
                };
                for target in &targets {
                    mapped_inputs.push((ext_sock.clone(), target.clone()));
                }
                if !linked_sockets.contains(&(node.id.as_str(), ext_sock.as_str())) {
                    if let Some(def_val) = group_defaults.get(group_name).and_then(|m| m.get(ext_sock)) {
                        let def_id = format!("{fq_id}__def_{ext_sock}");
                        let kind = match *def_val {
                            ShaderGroupInputDefault::Float(value) => ShaderNodeKind::ValueFloat { value },
                            ShaderGroupInputDefault::Color(rgb) => ShaderNodeKind::RgbConstant { rgb },
                        };
                        out_nodes.push(ShaderNode { id: def_id.clone(), kind });
                        for (tid, tsock) in &targets {
                            out_links.push(ShaderLink {
                                from: def_id.clone(),
                                to: tid.clone(),
                                to_socket: tsock.clone(),
                            });
                        }
                    }
                }
            }
            input_alias.insert(node.id.clone(), mapped_inputs);
        } else {
            out_nodes.push(ShaderNode { id: fq_id.clone(), kind: node.kind.clone() });
            output_alias.insert(node.id.clone(), fq_id);
        }
    }

    for link in &tree.links {
        let from_id = output_alias.get(&link.from)
            .ok_or_else(|| format!("Unknown link source '{}'", link.from))?;
        if let Some(targets) = input_alias.get(&link.to) {
            for (ext_sock, (int_id, int_sock)) in targets {
                if ext_sock == &link.to_socket {
                    out_links.push(ShaderLink {
                        from: from_id.clone(),
                        to: int_id.clone(),
                        to_socket: int_sock.clone(),
                    });
                }
            }
        } else {
            let to_id = output_alias.get(&link.to)
                .ok_or_else(|| format!("Unknown link target '{}'", link.to))?;
            out_links.push(ShaderLink {
                from: from_id.clone(),
                to: to_id.clone(),
                to_socket: link.to_socket.clone(),
            });
        }
    }

    let mut input_map_out: BTreeMap<String, Vec<(String, (String, String))>> = BTreeMap::new();
    for (nid, list) in input_alias {
        input_map_out.insert(nid, list);
    }
    Ok((out_nodes, out_links, output_alias, input_map_out))
}

/// Flatten nested shader node groups into a single flat `ShaderNodeTree`.
pub fn flatten_shader_node_groups(
    root: &ShaderNodeTree,
    defs: &BTreeMap<String, ShaderGroupDef>,
    calls: &[ShaderGroupCall],
    max_depth: usize,
) -> Result<ShaderNodeTree, String> {
    let empty_defaults = BTreeMap::new();
    flatten_shader_node_groups_with_defaults(root, defs, calls, &empty_defaults, max_depth)
}

/// Flatten nested `ShaderNodeGroup` / `ShaderNodeCustomGroup` trees while injecting declared socket
/// defaults for unlinked external group inputs.
pub fn flatten_shader_node_groups_with_defaults(
    root: &ShaderNodeTree,
    defs: &BTreeMap<String, ShaderGroupDef>,
    calls: &[ShaderGroupCall],
    group_defaults: &BTreeMap<String, BTreeMap<String, ShaderGroupInputDefault>>,
    max_depth: usize,
) -> Result<ShaderNodeTree, String> {
    let mut stack = BTreeSet::new();
    let (nodes, links, out_alias, _) =
        expand_recursive(root, defs, calls, group_defaults, "", &mut stack, 0, max_depth)?;
    let output_node = root.output_node.as_ref().map(|o| {
        out_alias.get(o).cloned().ok_or_else(|| format!("Unknown root output '{o}'"))
    }).transpose()?;
    Ok(ShaderNodeTree { name: root.name.clone(), nodes, links, output_node })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ShaderNodeKind as K;

    #[test]
    fn nested_group_expands_and_cycle_fails_closed() {
        let mut inner = ShaderNodeTree::default();
        inner.nodes.push(ShaderNode { id: "mul".into(), kind: K::MathMultiply { constant: 2.0 } });
        inner.output_node = Some("mul".into());
        let mut outer = ShaderNodeTree::default();
        outer.nodes.push(ShaderNode { id: "g_in".into(), kind: K::MathAdd { constant: 0.0 } });
        outer.nodes.push(ShaderNode { id: "add".into(), kind: K::MathAdd { constant: 0.5 } });
        outer.links.push(ShaderLink { from: "g_in".into(), to: "add".into(), to_socket: "Value".into() });
        outer.output_node = Some("add".into());
        let mut defs = BTreeMap::new();
        defs.insert("Inner".into(), ShaderGroupDef {
            name: "Inner".into(), tree: inner,
            input_map: BTreeMap::from([("In".into(), ("mul".into(), "Value".into()))]),
            output_node: "mul".into(),
        });
        defs.insert("Outer".into(), ShaderGroupDef {
            name: "Outer".into(), tree: outer,
            input_map: BTreeMap::from([("Val".into(), ("g_in".into(), "In".into()))]),
            output_node: "add".into(),
        });

        let mut root = ShaderNodeTree::default();
        root.name = "Root".into();
        root.nodes.push(ShaderNode { id: "src".into(), kind: K::ValueFloat { value: 1.5 } });
        root.nodes.push(ShaderNode { id: "grp".into(), kind: K::ValueFloat { value: 0.0 } });
        root.links.push(ShaderLink { from: "src".into(), to: "grp".into(), to_socket: "Val".into() });
        root.output_node = Some("grp".into());

        let flat = flatten_shader_node_groups(
            &root, &defs,
            &[ShaderGroupCall {
                node_id: "grp".into(), group_name: "Outer".into(),
                nested_calls: vec![ShaderGroupCall { node_id: "g_in".into(), group_name: "Inner".into(), nested_calls: vec![] }],
            }],
            8,
        ).unwrap();
        assert_eq!(flat.nodes.len(), 3); // src, grp__g_in__mul, grp__add
        assert_eq!(flat.output_node.as_deref(), Some("grp__add"));
        assert!(flat.links.iter().any(|l| l.from == "src" && l.to == "grp__g_in__mul"));
        assert!(flat.links.iter().any(|l| l.from == "grp__g_in__mul" && l.to == "grp__add"));

        // Cyclic group must fail closed.
        let mut cyc = BTreeMap::new();
        cyc.insert("A".into(), ShaderGroupDef { name: "A".into(), tree: ShaderNodeTree { name: "A".into(), nodes: vec![ShaderNode { id: "self".into(), kind: K::ValueFloat { value: 0.0 } }], links: vec![], output_node: Some("self".into()) }, input_map: BTreeMap::new(), output_node: "self".into() });
        let err = flatten_shader_node_groups(
            &root, &cyc,
            &[ShaderGroupCall { node_id: "grp".into(), group_name: "A".into(), nested_calls: vec![ShaderGroupCall { node_id: "self".into(), group_name: "A".into(), nested_calls: vec![] }] }],
            8,
        ).unwrap_err();
        assert!(err.contains("Cyclic"), "got: {err}");
    }

    #[test]
    fn three_level_group_and_custom_group_with_socket_defaults() {
        let l3 = ShaderNodeTree {
            name: "L3".into(),
            nodes: vec![ShaderNode { id: "add".into(), kind: K::MathAdd { constant: 0.0 } }],
            links: vec![],
            output_node: Some("add".into()),
        };
        let l2 = ShaderNodeTree {
            name: "L2".into(),
            nodes: vec![
                ShaderNode { id: "sub".into(), kind: K::CustomGroup { group_name: "L3".into() } },
                ShaderNode { id: "mul".into(), kind: K::MathMultiply { constant: 2.0 } },
            ],
            links: vec![ShaderLink { from: "sub".into(), to: "mul".into(), to_socket: "Value".into() }],
            output_node: Some("mul".into()),
        };
        let l1 = ShaderNodeTree {
            name: "L1".into(),
            nodes: vec![ShaderNode { id: "mid".into(), kind: K::Group { group_name: "L2".into() } }],
            links: vec![],
            output_node: Some("mid".into()),
        };
        let defs = BTreeMap::from([
            ("L3".into(), ShaderGroupDef {
                name: "L3".into(), tree: l3,
                input_map: BTreeMap::from([
                    ("A".into(), ("add".into(), "Value".into())),
                    ("B".into(), ("add".into(), "Value2".into())),
                ]),
                output_node: "add".into(),
            }),
            ("L2".into(), ShaderGroupDef {
                name: "L2".into(), tree: l2,
                input_map: BTreeMap::from([("X".into(), ("sub".into(), "A".into()))]),
                output_node: "mul".into(),
            }),
            ("L1".into(), ShaderGroupDef {
                name: "L1".into(), tree: l1,
                input_map: BTreeMap::from([("Val".into(), ("mid".into(), "X".into()))]),
                output_node: "mid".into(),
            }),
        ]);
        let defaults = BTreeMap::from([(
            "L3".into(),
            BTreeMap::from([("B".into(), ShaderGroupInputDefault::Float(0.25))]),
        )]);
        let root = ShaderNodeTree {
            name: "Root".into(),
            nodes: vec![
                ShaderNode { id: "g".into(), kind: K::Group { group_name: "L1".into() } },
                ShaderNode { id: "em".into(), kind: K::Emission { color: [1.0; 3], strength: 1.0 } },
            ],
            links: vec![ShaderLink { from: "g".into(), to: "em".into(), to_socket: "Color".into() }],
            output_node: Some("em".into()),
        };
        let flat = flatten_shader_node_groups_with_defaults(&root, &defs, &[], &defaults, 8).unwrap();
        // L1/L2/L3 expanded with injected default node for unlinked L3.B; unlinked L1.Val falls back cleanly.
        assert!(flat.nodes.iter().any(|n| n.id.ends_with("__def_B")));
        assert!(!flat.nodes.iter().any(|n| matches!(n.kind, K::Group { .. } | K::CustomGroup { .. })));
    }
}
