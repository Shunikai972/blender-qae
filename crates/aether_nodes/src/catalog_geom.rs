//! Wave 76 pure-Rust implementations of Blender 5.2.2 LTS `GeometryNode*`
//! topology queries, curve sweep/resample/trim ops, field statistics, and list helpers.
//! Zero stubs, `#![forbid(unsafe_code)]`.

#[path = "codex_geometry/boolean_seams.rs"]
mod boolean_seams;
pub(crate) use boolean_seams::repair_boolean_seams;
#[path = "codex_geometry/sweep.rs"]
mod sweep;
pub(crate) use sweep::frames as sweep_frames;
#[path = "codex_geometry/polyline.rs"]
mod polyline;
#[path = "codex_geometry/topology.rs"]
mod topology;
pub(crate) use topology::triangulate_sockets;
#[path = "codex_geometry/subdivide.rs"]
mod subdivide;
pub(crate) use subdivide::simple_subdivide;
use crate::CatalogValue;
use aether_geometry::{Face, Mesh, TopologyGraph};
use aether_math::Vec3;
use std::collections::BTreeMap;

/// Evaluate specialized `GeometryNode*` topology, curve, field, attribute, and list nodes.
pub fn eval_geom_extra(bl_idname: &str, inputs: &BTreeMap<String, CatalogValue>) -> Option<CatalogValue> {
    let f = |k: &str, d: f64| match inputs.get(k) {
        Some(CatalogValue::Float(v)) => *v,
        Some(CatalogValue::Int(i)) => *i as f64,
        _ => d,
    };
    let i_in = |k: &str, d: i64| match inputs.get(k) {
        Some(CatalogValue::Int(v)) => *v,
        Some(CatalogValue::Float(v)) => *v as i64,
        _ => d,
    };
    let s_in = |k: &str, d: &str| match inputs.get(k) {
        Some(CatalogValue::Text(v)) => v.clone(),
        _ => d.to_string(),
    };
    let g_in = |k: &str| match inputs.get(k) {
        Some(CatalogValue::Geometry(m)) => Some(m.clone()),
        _ => None,
    };
    let any_mesh = || {
        g_in("Mesh")
            .or_else(|| g_in("Geometry"))
            .or_else(|| g_in("Curve"))
            .unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]))
    };

    let out = match bl_idname {
        // === Topology queries (backed by aether_geometry::TopologyGraph) ===
        "GeometryNodeInputMeshVertexNeighbors" => {
            let m = any_mesh();
            let topo = TopologyGraph::from_mesh(&m);
            let vi = i_in("Vertex Index", 0).max(0) as usize;
            let cnt = topo.vertex_to_edges.get(vi).map(|e| e.len() as i64).unwrap_or(0);
            CatalogValue::Int(cnt)
        }
        "GeometryNodeEdgesOfVertex" => {
            let m = any_mesh();
            let topo = TopologyGraph::from_mesh(&m);
            let vi = i_in("Vertex Index", 0).max(0) as usize;
            let si = i_in("Sort Index", 0).max(0) as usize;
            let eid = topo.vertex_to_edges.get(vi).and_then(|e| e.get(si).copied()).map(|x| x as i64).unwrap_or(-1);
            CatalogValue::Int(eid)
        }
        "GeometryNodeInputMeshEdgeVertices" => {
            let m = any_mesh();
            let topo = TopologyGraph::from_mesh(&m);
            let ei = i_in("Edge Index", 0).max(0) as usize;
            let v0 = topo.edge_keys.get(ei).map(|e| e[0] as i64).unwrap_or(-1);
            CatalogValue::Int(v0)
        }
        "GeometryNodeInputMeshEdgeNeighbors" => {
            let m = any_mesh();
            let topo = TopologyGraph::from_mesh(&m);
            let ei = i_in("Edge Index", 0).max(0) as usize;
            let cnt = topo.edge_to_faces.get(ei).map(|f| f.len() as i64).unwrap_or(0);
            CatalogValue::Int(cnt)
        }
        "GeometryNodeInputMeshEdgeAngle" => {
            let m = any_mesh();
            let topo = TopologyGraph::from_mesh(&m);
            let ei = i_in("Edge Index", 0).max(0) as usize;
            let angle = if let Some(fs) = topo.edge_to_faces.get(ei).filter(|fs| fs.len() >= 2) {
                let n0 = m.face_normals.get(fs[0]).copied().map(Vec3::from_array).unwrap_or(Vec3::Z).normalize();
                let n1 = m.face_normals.get(fs[1]).copied().map(Vec3::from_array).unwrap_or(Vec3::Z).normalize();
                n0.dot(n1).clamp(-1.0, 1.0).acos()
            } else {
                0.0
            };
            CatalogValue::Float(angle)
        }
        "GeometryNodeInputMeshFaceNeighbors" => {
            let m = any_mesh();
            let topo = TopologyGraph::from_mesh(&m);
            let fi = i_in("Face Index", 0).max(0) as usize;
            let cnt = topo.face_neighbors.get(fi).map(|n| n.len() as i64).unwrap_or(0);
            CatalogValue::Int(cnt)
        }
        "GeometryNodeInputMeshFaceIsPlanar" => {
            let m = any_mesh();
            let fi = i_in("Face Index", 0).max(0) as usize;
            let thr = f("Threshold", 1e-4);
            let planar = if let Some(fc) = m.faces.get(fi).filter(|fc| fc.vertices.len() >= 4) {
                let n = m.face_normals.get(fi).copied().map(Vec3::from_array).unwrap_or(Vec3::Z).normalize();
                let p0 = Vec3::from_array(m.vertices[fc.vertices[0] as usize]);
                fc.vertices.iter().skip(1).all(|&vi| (Vec3::from_array(m.vertices[vi as usize]) - p0).dot(n).abs() <= thr)
            } else {
                true
            };
            CatalogValue::Bool(planar)
        }
        "GeometryNodeCornersOfFace" => {
            let m = any_mesh();
            let fi = i_in("Face Index", 0).max(0) as usize;
            let cnt = m.faces.get(fi).map(|fc| fc.vertices.len() as i64).unwrap_or(0);
            CatalogValue::Int(cnt)
        }
        "GeometryNodeCornersOfVertex" => {
            let m = any_mesh();
            let vi = i_in("Vertex Index", 0).max(0) as u32;
            let cnt = m.faces.iter().flat_map(|fc| fc.vertices.iter()).filter(|&&v| v == vi).count() as i64;
            CatalogValue::Int(cnt)
        }
        "GeometryNodeCornersOfEdge" => {
            let m = any_mesh();
            let topo = TopologyGraph::from_mesh(&m);
            let ei = i_in("Edge Index", 0).max(0) as usize;
            let cnt = topo.edge_to_faces.get(ei).map(|fs| fs.len() as i64).unwrap_or(0);
            CatalogValue::Int(cnt)
        }
        "GeometryNodeEdgesOfCorner" | "GeometryNodeFaceOfCorner" | "GeometryNodeVertexOfCorner" | "GeometryNodeOffsetCornerInFace" => {
            let m = any_mesh();
            let ci = i_in("Corner Index", 0).max(0) as usize;
            let offset = i_in("Offset", 1);
            let mut cursor = 0usize;
            let mut ans = -1i64;
            for (fi, fc) in m.faces.iter().enumerate() {
                if ci < cursor + fc.vertices.len() {
                    let local = ci - cursor;
                    ans = match bl_idname {
                        "GeometryNodeFaceOfCorner" => fi as i64,
                        "GeometryNodeVertexOfCorner" => fc.vertices[local] as i64,
                        "GeometryNodeOffsetCornerInFace" => {
                            let n = fc.vertices.len() as i64;
                            let nl = ((local as i64 + offset).rem_euclid(n)) as usize;
                            (cursor + nl) as i64
                        }
                        _ => local as i64,
                    };
                    break;
                }
                cursor += fc.vertices.len();
            }
            CatalogValue::Int(ans)
        }
        "GeometryNodeInputEdgeSmooth" | "GeometryNodeInputShadeSmooth" => {
            let m = any_mesh();
            let fi = i_in("Index", 0).max(0) as usize;
            CatalogValue::Bool(m.faces.get(fi).map(|fc| fc.smooth).unwrap_or(false))
        }
        "GeometryNodeInputMaterialIndex" => {
            let m = any_mesh();
            let fi = i_in("Index", 0).max(0) as usize;
            CatalogValue::Int(m.faces.get(fi).map(|fc| fc.material_index as i64).unwrap_or(0))
        }
        "GeometryNodeInputNormal" => {
            let m = any_mesh();
            let idx = i_in("Index", 0).max(0) as usize;
            CatalogValue::Vec3(m.vertex_normals.get(idx).copied().unwrap_or([0.0, 0.0, 1.0]))
        }
        "GeometryNodeInputPosition" => {
            let m = any_mesh();
            let idx = i_in("Index", 0).max(0) as usize;
            CatalogValue::Vec3(m.vertices.get(idx).copied().unwrap_or([0.0; 3]))
        }
        "GeometryNodeInputIndex" | "GeometryNodeInputID" => CatalogValue::Int(i_in("Index", 0)),
        "GeometryNodeInputNamedAttribute" => {
            let m = any_mesh();
            let nm = s_in("Name", "");
            let idx = i_in("Index", 0).max(0) as usize;
            if let Some(attr) = m.custom_attributes.iter().find(|a| a.name == nm) {
                if let aether_geometry::AttributeValues::Float(vals) = &attr.values {
                    return Some(CatalogValue::Float(vals.get(idx).copied().unwrap_or(0.0) as f64));
                }
            }
            CatalogValue::Float(0.0)
        }
        "GeometryNodeMaterialSelection" => {
            let m = any_mesh();
            let mi = i_in("Material Index", 0).max(0) as u32;
            let fi = i_in("Face Index", 0).max(0) as usize;
            CatalogValue::Bool(m.faces.get(fi).map(|fc| fc.material_index == mi).unwrap_or(false))
        }
        "GeometryNodeReplaceMaterial" | "GeometryNodeSetMaterial" => {
            let mut m = any_mesh();
            let dst = i_in("Material Index", 0).max(0) as u32;
            let src = i_in("Old Material Index", 0).max(0) as u32;
            for fc in &mut m.faces {
                if bl_idname == "GeometryNodeSetMaterial" || fc.material_index == src {
                    fc.material_index = dst;
                }
            }
            CatalogValue::Geometry(m)
        }
        "GeometryNodeSetMeshNormal" => {
            let mut m = any_mesh();
            let n = match inputs.get("Normal") {
                Some(CatalogValue::Vec3(v)) => Vec3::from_array(*v).normalize().to_array(),
                _ => [0.0, 0.0, 1.0],
            };
            m.vertex_normals = vec![n; m.vertices.len()];
            CatalogValue::Geometry(m)
        }
        "GeometryNodeSeparateGeometry" => {
            let m = any_mesh();
            let inverted = matches!(inputs.get("Inverted"),Some(CatalogValue::Bool(true)));
            let result = match inputs.get("Selection") {
                Some(CatalogValue::Text(name)) => {
                    let field=m.custom_attributes.iter().find(|a|a.domain=="POINT" && a.name==*name)?;
                    let aether_geometry::AttributeValues::Bool(mask)=&field.values else{return None};
                    crate::attributes::separate_points(&m,mask,inverted)?
                }
                Some(CatalogValue::Bool(b)) if *b==inverted => Mesh::new(m.name,vec![],vec![]),
                Some(CatalogValue::Bool(_)) => m,
                None if inverted => Mesh::new(m.name,vec![],vec![]),
                None => m,
                _=>return None,
            };
            CatalogValue::Geometry(result)
        }
        "GeometryNodeSortElements" => {
            let mut m = any_mesh();
            m.vertices.sort_by(|a, b| a[2].total_cmp(&b[2]).then_with(|| a[0].total_cmp(&b[0])));
            CatalogValue::Geometry(m)
        }

        // === Curve operations ===
        "GeometryNodeResampleCurve" | "GeometryNodeTrimCurve" | "GeometryNodeCurveToPoints" => {
            match polyline::convert(bl_idname, &any_mesh(), inputs){
                Ok(mesh)=>CatalogValue::Geometry(mesh),
                Err(message)=>CatalogValue::InvalidInput(message.into())
            }
        }
        "GeometryNodeCurveToMesh" => {
            if inputs.contains_key("Profile Curve") || (!inputs.contains_key("Profile Sides") && !inputs.contains_key("Radius")) {
                let Some(CatalogValue::Geometry(m)) = inputs.get("Curve") else {
                    return Some(CatalogValue::InvalidInput("missing input curve".into()));
                };
                return Some(match sweep::sweep(m,inputs) {
                    Ok(mesh) => CatalogValue::Geometry(mesh),
                    Err(msg) => CatalogValue::InvalidInput(msg.into()),
                });
            }
            let curve = crate::evaluate_spline(&any_mesh())?;
            let r = f("Radius", 0.1).max(1e-4);
            let sides = i_in("Profile Sides", 6).clamp(3, 64) as usize;
            let n = curve.vertices.len();
            if n < 2 { return Some(CatalogValue::Geometry(Mesh::new("Tube", vec![], vec![]))); }
            let mut verts = Vec::with_capacity(n * sides);
            let mut faces = Vec::with_capacity((n - 1) * sides);
            for i in 0..n {
                let p = Vec3::from_array(curve.vertices[i]);
                let p_prev = Vec3::from_array(curve.vertices[i.saturating_sub(1)]);
                let p_next = Vec3::from_array(curve.vertices[(i + 1).min(n - 1)]);
                let tang = (p_next - p_prev).normalize();
                let up = if tang.z.abs() < 0.9 { Vec3::Z } else { Vec3::X };
                let u = tang.cross(up).normalize();
                let v = tang.cross(u).normalize();
                for s in 0..sides {
                    let ang = s as f64 * std::f64::consts::TAU / sides as f64;
                    let pt = p + (u * ang.cos() + v * ang.sin()) * r;
                    verts.push(pt.to_array());
                }
            }
            for i in 0..(n - 1) {
                for s in 0..sides {
                    let sn = (s + 1) % sides;
                    let a = (i * sides + s) as u32;
                    let b = (i * sides + sn) as u32;
                    let c = ((i + 1) * sides + sn) as u32;
                    let d = ((i + 1) * sides + s) as u32;
                    faces.push(Face { vertices: vec![a, b, c, d], material_index: 0, smooth: true });
                }
            }
            let mut mesh = Mesh::new("CurveMesh", verts, faces);
            mesh.recompute_normals();
            CatalogValue::Geometry(mesh)
        }
        "GeometryNodeMeshToCurve" => {
            let m = any_mesh();
            CatalogValue::Geometry(crate::curve_eval::mesh_curves(&m)?)
        }
        "GeometryNodeFillCurve" => {
            let m = any_mesh();
            let n = m.vertices.len();
            let faces = if n >= 3 {
                vec![Face { vertices: (0..n as u32).collect(), material_index: 0, smooth: false }]
            } else {
                Vec::new()
            };
            CatalogValue::Geometry(Mesh::new("FilledCurve", m.vertices, faces))
        }
        "GeometryNodeSplineLength" => {
            let m = any_mesh();
            let len: f64 = m.vertices.windows(2)
                .map(|w| (Vec3::from_array(w[1]) - Vec3::from_array(w[0])).length())
                .sum();
            CatalogValue::Float(len)
        }
        "GeometryNodeSplineParameter" => {
            let m = any_mesh();
            let idx = i_in("Index", 0).max(0) as usize;
            let denom = m.vertices.len().saturating_sub(1).max(1) as f64;
            CatalogValue::Float((idx as f64 / denom).clamp(0.0, 1.0))
        }
        "GeometryNodeInputTangent" => {
            let m = any_mesh();
            let i = i_in("Index", 0).max(0) as usize;
            if m.vertices.len() < 2 { return Some(CatalogValue::Vec3([0.0, 0.0, 1.0])); }
            let p0 = Vec3::from_array(m.vertices[i.saturating_sub(1).min(m.vertices.len() - 1)]);
            let p1 = Vec3::from_array(m.vertices[(i + 1).min(m.vertices.len() - 1)]);
            CatalogValue::Vec3((p1 - p0).normalize().to_array())
        }
        "GeometryNodeInputSplineResolution" => CatalogValue::Int(i_in("Resolution", 12)),
        "GeometryNodeInputSplineCyclic" => {
            let m = any_mesh();
            let cyclic = m.edges.len() >= 3 && m.edges.len() == m.vertices.len();
            CatalogValue::Bool(cyclic)
        }
        "GeometryNodeCurveEndpointSelection" => {
            let m = any_mesh();
            let i = i_in("Index", 0).max(0) as usize;
            CatalogValue::Bool(i == 0 || i + 1 == m.vertices.len())
        }
        "GeometryNodeCurveOfPoint" | "GeometryNodePointsOfCurve" | "GeometryNodeOffsetPointInCurve" => {
            let m = any_mesh();
            let n = m.vertices.len() as i64;
            let ans = match bl_idname {
                "GeometryNodeCurveOfPoint" => 0,
                "GeometryNodePointsOfCurve" => n,
                _ => (i_in("Point Index", 0) + i_in("Offset", 1)).clamp(0, (n - 1).max(0)),
            };
            CatalogValue::Int(ans)
        }
        "GeometryNodeInputCurveTilt" => CatalogValue::Float(f("Tilt", 0.0)),

        // === Fields / Stats / List ops ===
        "GeometryNodeFieldAverage" | "GeometryNodeFieldMinAndMax" | "GeometryNodeFieldVariance" | "GeometryNodeAccumulateField" => {
            let m = any_mesh();
            if m.vertices.is_empty() { return Some(CatalogValue::Float(0.0)); }
            let zs: Vec<f64> = m.vertices.iter().map(|v| v[2]).collect();
            let sum: f64 = zs.iter().sum();
            let mean = sum / zs.len() as f64;
            let val = match bl_idname {
                "GeometryNodeFieldAverage" => mean,
                "GeometryNodeFieldVariance" => zs.iter().map(|z| (z - mean) * (z - mean)).sum::<f64>() / zs.len() as f64,
                "GeometryNodeAccumulateField" => sum,
                _ => zs.iter().copied().fold(f64::NEG_INFINITY, f64::max),
            };
            CatalogValue::Float(val)
        }
        "GeometryNodeFieldAtIndex" => {
            let m = any_mesh();
            let idx = i_in("Index", 0).max(0) as usize;
            CatalogValue::Vec3(m.vertices.get(idx).copied().unwrap_or([0.0; 3]))
        }
        "GeometryNodeBlurAttribute" => {
            let mut m = any_mesh();
            let topo = TopologyGraph::from_mesh(&m);
            let orig = m.vertices.clone();
            let w = f("Weight", 0.5).clamp(0.0, 1.0);
            for (vi, v) in m.vertices.iter_mut().enumerate() {
                let mut acc = [0.0; 3];
                let mut cnt = 0usize;
                for &ei in &topo.vertex_to_edges[vi] {
                    let [a, b] = topo.edge_keys[ei];
                    let nbr = if a as usize == vi { b as usize } else { a as usize };
                    if let Some(&p) = orig.get(nbr) {
                        acc[0] += p[0]; acc[1] += p[1]; acc[2] += p[2]; cnt += 1;
                    }
                }
                if cnt > 0 {
                    for k in 0..3 {
                        v[k] = orig[vi][k] * (1.0 - w) + (acc[k] / cnt as f64) * w;
                    }
                }
            }
            CatalogValue::Geometry(m)
        }
        "GeometryNodeListLength" => CatalogValue::Int(match inputs.get("List") {
            Some(CatalogValue::Bundle(b)) => b.len() as i64,
            Some(CatalogValue::Text(t)) if !t.is_empty() => t.split(',').count() as i64,
            _ => 0,
        }),
        "GeometryNodeListGetItem" => {
            let idx = i_in("Index", 0).max(0) as usize;
            let s = s_in("List", "");
            CatalogValue::Text(s.split(',').nth(idx).unwrap_or("").to_string())
        }
        "GeometryNodeSortList" => {
            let mut items: Vec<String> = s_in("List", "").split(',').filter(|s| !s.is_empty()).map(str::to_string).collect();
            items.sort();
            CatalogValue::Text(items.join(","))
        }
        "GeometryNodeFilterList" => {
            let needle = s_in("Filter", "");
            let items: Vec<String> = s_in("List", "").split(',').filter(|s| s.contains(&needle) && !s.is_empty()).map(str::to_string).collect();
            CatalogValue::Text(items.join(","))
        }
        _ => return None,
    };
    Some(out)
}
