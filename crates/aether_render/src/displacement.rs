#![forbid(unsafe_code)]
//! Real geometric vertex displacement driven by `ShaderNodeTree` height/vector outputs.
use aether_geometry::Mesh;
use aether_materials::{ShaderNodeKind as K, ShaderNodeTree};
use aether_math::Vec3;
use std::collections::{BTreeMap, BTreeSet};

/// Evaluate a scalar height/displacement graph at `world_pos`.
pub fn eval_displacement_scalar(tree: &ShaderNodeTree, world_pos: Vec3) -> Result<f32, String> {
    let out_id = tree.output_node.as_deref().ok_or("Missing displacement output node")?;
    let mut ids = BTreeMap::new();
    for (i, n) in tree.nodes.iter().enumerate() {
        if ids.insert(n.id.as_str(), i).is_some() {
            return Err("Duplicate shader node id".into());
        }
    }
    let out_idx = *ids.get(out_id).ok_or("Unknown displacement output node")?;
    let mut links = vec![BTreeMap::new(); ids.len()];
    for l in &tree.links {
        let from = *ids.get(l.from.as_str()).ok_or("Unknown source node")?;
        let to = *ids.get(l.to.as_str()).ok_or("Unknown dest node")?;
        links[to].insert(l.to_socket.as_str(), from);
    }
    let mut memo = BTreeMap::new();
    let mut visiting = BTreeSet::new();
    eval_vec_node(tree, &links, out_idx, world_pos, &mut memo, &mut visiting).map(|v| v[0])
}

fn eval_vec_node(
    tree: &ShaderNodeTree,
    links: &[BTreeMap<&str, usize>],
    idx: usize,
    pos: Vec3,
    memo: &mut BTreeMap<usize, [f32; 3]>,
    visiting: &mut BTreeSet<usize>,
) -> Result<[f32; 3], String> {
    if let Some(&v) = memo.get(&idx) {
        return Ok(v);
    }
    if !visiting.insert(idx) {
        return Err("Cyclic displacement graph".into());
    }
    let val = |socket: &str, def: f32, memo: &mut BTreeMap<usize, [f32; 3]>, vis: &mut BTreeSet<usize>| -> Result<f32, String> {
        if let Some(&s) = links[idx].get(socket) {
            Ok(eval_vec_node(tree, links, s, pos, memo, vis)?[0])
        } else {
            Ok(def)
        }
    };
    let vec_in = |socket: &str, memo: &mut BTreeMap<usize, [f32; 3]>, vis: &mut BTreeSet<usize>| -> Result<[f32; 3], String> {
        if let Some(&s) = links[idx].get(socket) {
            eval_vec_node(tree, links, s, pos, memo, vis)
        } else {
            Ok([pos.x as f32, pos.y as f32, pos.z as f32])
        }
    };
    let res = match &tree.nodes[idx].kind {
        K::TexCoordObject => [pos.x as f32, pos.y as f32, pos.z as f32],
        K::Mapping { offset, scale } => {
            let v = vec_in("Vector", memo, visiting)?;
            [
                v[0] * scale[0] as f32 + offset[0] as f32,
                v[1] * scale[1] as f32 + offset[1] as f32,
                v[2] * scale[2] as f32 + offset[2] as f32,
            ]
        }
        K::ValueFloat { value } => [*value; 3],
        K::RgbConstant { rgb } => *rgb,
        K::SeparateXyz { axis } => {
            let v = vec_in("Vector", memo, visiting)?;
            [v[(*axis).min(2)]; 3]
        }
        K::CombineXyz { x, y, z } => [
            val("X", *x, memo, visiting)?,
            val("Y", *y, memo, visiting)?,
            val("Z", *z, memo, visiting)?,
        ],
        K::TexNoise { scale } => {
            let v = vec_in("Vector", memo, visiting)?;
            let n = aether_materials::noise_3d(Vec3::new(v[0] as f64, v[1] as f64, v[2] as f64), *scale) as f32;
            [n; 3]
        }
        K::TexChecker { scale } => {
            let v = vec_in("Vector", memo, visiting)?;
            let c = aether_materials::checker_3d(Vec3::new(v[0] as f64, v[1] as f64, v[2] as f64), *scale) as f32;
            [c; 3]
        }
        K::TexWave { scale, distortion } => {
            let v = vec_in("Vector", memo, visiting)?;
            let p = Vec3::new(v[0] as f64, v[1] as f64, v[2] as f64);
            let n = aether_materials::noise_3d(p, *scale);
            let w = (0.5 + 0.5 * (p.x * *scale * std::f64::consts::PI + n * *distortion).sin()) as f32;
            [w; 3]
        }
        K::MathAdd { constant } => [val("Value", 0.0, memo, visiting)? + val("Value2", *constant, memo, visiting)?; 3],
        K::MathSubtract { constant } => [val("Value", 0.0, memo, visiting)? - val("Value2", *constant, memo, visiting)?; 3],
        K::MathMultiply { constant } => [val("Value", 1.0, memo, visiting)? * val("Value2", *constant, memo, visiting)?; 3],
        K::MathSine => [val("Value", 0.0, memo, visiting)?.sin(); 3],
        K::MathCosine => [val("Value", 0.0, memo, visiting)?.cos(); 3],
        K::Displacement { scale } => {
            let h = val("Height", 0.0, memo, visiting)?;
            let mid = val("Midlevel", 0.5, memo, visiting)?;
            [(h - mid) * *scale; 3]
        }
        K::VectorDisplacement { scale } => {
            let v = vec_in("Vector", memo, visiting)?;
            [v[0] * *scale, v[1] * *scale, v[2] * *scale]
        }
        other => return Err(format!("Unsupported displacement node: {other:?}")),
    };
    visiting.remove(&idx);
    memo.insert(idx, res);
    Ok(res)
}

/// Displace every vertex of `mesh` along its smooth vertex normal (scalar `Displacement`)
/// or directly in object/world space (`VectorDisplacement`).
pub fn apply_shader_displacement(mesh: &Mesh, tree: &ShaderNodeTree) -> Result<Mesh, String> {
    let out_id = tree.output_node.as_deref().ok_or("Missing displacement output node")?;
    let out_node = tree
        .nodes
        .iter()
        .find(|n| n.id == out_id)
        .ok_or("Unknown displacement output node")?;
    let is_vec = matches!(out_node.kind, K::VectorDisplacement { .. });
    let mut out = mesh.clone();
    if is_vec {
        let mut ids = BTreeMap::new();
        for (i, n) in tree.nodes.iter().enumerate() {
            ids.insert(n.id.as_str(), i);
        }
        let mut links = vec![BTreeMap::new(); ids.len()];
        for l in &tree.links {
            if let (Some(&f), Some(&t)) = (ids.get(l.from.as_str()), ids.get(l.to.as_str())) {
                links[t].insert(l.to_socket.as_str(), f);
            }
        }
        let oi = ids[out_id];
        for v in &mut out.vertices {
            let mut memo = BTreeMap::new();
            let mut vis = BTreeSet::new();
            let d = eval_vec_node(tree, &links, oi, Vec3::from_array(*v), &mut memo, &mut vis)?;
            v[0] += d[0] as f64;
            v[1] += d[1] as f64;
            v[2] += d[2] as f64;
        }
    } else {
        let mut normals = mesh.vertex_normals.clone();
        if normals.len() != mesh.vertices.len() {
            normals = vec![[0.0; 3]; mesh.vertices.len()];
            for f in &mesh.faces {
                if f.vertices.len() < 3 {
                    continue;
                }
                let p0 = Vec3::from_array(mesh.vertices[f.vertices[0] as usize]);
                let p1 = Vec3::from_array(mesh.vertices[f.vertices[1] as usize]);
                let p2 = Vec3::from_array(mesh.vertices[f.vertices[2] as usize]);
                let fnrm = (p1 - p0).cross(p2 - p0);
                for &vi in &f.vertices {
                    let slot = &mut normals[vi as usize];
                    slot[0] += fnrm.x;
                    slot[1] += fnrm.y;
                    slot[2] += fnrm.z;
                }
            }
            for n in &mut normals {
                let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                if l > 1e-12 {
                    n[0] /= l;
                    n[1] /= l;
                    n[2] /= l;
                }
            }
        }
        for (v, n) in out.vertices.iter_mut().zip(&normals) {
            let d = eval_displacement_scalar(tree, Vec3::from_array(*v))? as f64;
            v[0] += n[0] * d;
            v[1] += n[1] * d;
            v[2] += n[2] * d;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_geometry::Face;
    use aether_materials::{ShaderLink, ShaderNode};

    #[test]
    fn displacement_shifts_vertices_along_normal_and_rejects_cycles() {
        let plane = Mesh::new(
            "P",
            vec![[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
            vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
        );
        let tree = ShaderNodeTree {
            name: "SinDisp".into(),
            output_node: Some("disp".into()),
            nodes: vec![
                ShaderNode { id: "tc".into(), kind: K::TexCoordObject },
                ShaderNode { id: "sx".into(), kind: K::SeparateXyz { axis: 0 } },
                ShaderNode { id: "sn".into(), kind: K::MathSine },
                ShaderNode { id: "disp".into(), kind: K::Displacement { scale: 0.5 } },
            ],
            links: vec![
                ShaderLink { from: "tc".into(), to: "sx".into(), to_socket: "Vector".into() },
                ShaderLink { from: "sx".into(), to: "sn".into(), to_socket: "Value".into() },
                ShaderLink { from: "sn".into(), to: "disp".into(), to_socket: "Height".into() },
            ],
        };
        let d = apply_shader_displacement(&plane, &tree).unwrap();
        let expected_0 = (0.0f32.sin() - 0.5) * 0.5;
        let expected_1 = (1.0f32.sin() - 0.5) * 0.5;
        assert!((d.vertices[0][2] - expected_0 as f64).abs() < 1e-6);
        assert!((d.vertices[1][2] - expected_1 as f64).abs() < 1e-6);
        let mut cyc = tree;
        cyc.links.push(ShaderLink { from: "disp".into(), to: "sn".into(), to_socket: "Value".into() });
        assert!(apply_shader_displacement(&plane, &cyc).is_err());
    }
}
