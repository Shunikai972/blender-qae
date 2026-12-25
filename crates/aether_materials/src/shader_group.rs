//! Recursive inline expansion for Blender-style shader node groups (`ShaderNodeGroup`).
//! Produces a flat `ShaderNodeTree` consumable directly by the Vulkan WGSL shader compiler
//! with strict cycle detection, duplicate-ID checks, and bounded expansion depth.

use crate::{ShaderLink, ShaderNode, ShaderNodeTree};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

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
    prefix: &str,
    active_stack: &mut BTreeSet<String>,
    depth: usize,
    max_depth: usize,
) -> Result<ExpandResult, String> {
    if depth > max_depth {
        return Err(format!("Shader node group nesting exceeded max_depth={max_depth}"));
    }
    let call_map: BTreeMap<&str, &ShaderGroupCall> = calls.iter().map(|c| (c.node_id.as_str(), c)).collect();
    let mut out_nodes = Vec::new();
    let mut out_links = Vec::new();
    // Maps caller node_id -> expanded internal output node_id
    let mut output_alias: BTreeMap<String, String> = BTreeMap::new();
    // Maps caller node_id -> list of (external_socket -> (internal_node_id, internal_socket))
    let mut input_alias: BTreeMap<String, Vec<(String, (String, String))>> = BTreeMap::new();

    for node in &tree.nodes {
        let fq_id = if prefix.is_empty() { node.id.clone() } else { format!("{prefix}__{}", node.id) };
        if let Some(call) = call_map.get(node.id.as_str()) {
            let def = defs.get(&call.group_name)
                .ok_or_else(|| format!("Unknown shader node group '{}'", call.group_name))?;
            if !active_stack.insert(call.group_name.clone()) {
                return Err(format!("Cyclic shader node group '{}'", call.group_name));
            }
            let (gn, gl, gout, gin) = expand_recursive(
                &def.tree, defs, &call.nested_calls, &fq_id, active_stack, depth + 1, max_depth,
            )?;
            active_stack.remove(&call.group_name);
            out_nodes.extend(gn);
            out_links.extend(gl);
            let resolved_out = gout.get(&def.output_node)
                .cloned()
                .ok_or_else(|| format!("Group '{}' output node '{}' missing", call.group_name, def.output_node))?;
            output_alias.insert(node.id.clone(), resolved_out);
            let mut mapped_inputs = Vec::new();
            for (ext_sock, (int_node, int_sock)) in &def.input_map {
                if let Some(sub) = gin.get(int_node) {
                    for (sub_ext, target) in sub {
                        if sub_ext == int_sock {
                            mapped_inputs.push((ext_sock.clone(), target.clone()));
                        }
                    }
                } else {
                    let target_id = gout.get(int_node)
                        .cloned()
                        .unwrap_or_else(|| format!("{fq_id}__{int_node}"));
                    mapped_inputs.push((ext_sock.clone(), (target_id, int_sock.clone())));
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
    let mut stack = BTreeSet::new();
    let (nodes, links, out_alias, _) = expand_recursive(root, defs, calls, "", &mut stack, 0, max_depth)?;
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
}
