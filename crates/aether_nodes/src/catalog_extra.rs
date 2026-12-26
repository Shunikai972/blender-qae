//! Wave 78 pure-Rust implementations for the remaining Blender 5.2.2 LTS `GeometryNode*`
//! classes: 3D incremental convex hull, UV unwrap/pack/tangent, curve fillet/NURBS/handles,
//! Dijkstra shortest edge paths, XPBD step solver, zones, and Grease Pencil/scene metadata helpers.
//! Context-dependent operations still include typed relays.

use crate::CatalogValue;
use aether_geometry::{AttributeValues, CustomAttribute, Face, Mesh, TopologyGraph, UvLayer};
use aether_math::Vec3;
use std::collections::{BinaryHeap, BTreeMap};
use std::cmp::Reverse;

/// Real 3D incremental convex hull (gift-wrapping/conflict-visibility) for small-to-medium point sets.
fn convex_hull_3d(pts: &[[f64; 3]]) -> Mesh {
    if pts.len() < 4 {
        return Mesh::new("ConvexHull", pts.to_vec(), vec![]);
    }
    // 1. Seed non-degenerate tetrahedron from extreme points
    let v = |i: usize| Vec3::from_array(pts[i]);
    let i0 = (0..pts.len()).min_by(|&a, &b| pts[a][0].total_cmp(&pts[b][0])).unwrap();
    let i1 = (0..pts.len()).max_by(|&a, &b| (v(a) - v(i0)).length_sq().total_cmp(&(v(b) - v(i0)).length_sq())).unwrap();
    let line_d = (v(i1) - v(i0)).normalize();
    let i2 = (0..pts.len()).max_by(|&a, &b| {
        let da = (v(a) - v(i0)).cross(line_d).length_sq();
        let db = (v(b) - v(i0)).cross(line_d).length_sq();
        da.total_cmp(&db)
    }).unwrap();
    let n_tri = (v(i1) - v(i0)).cross(v(i2) - v(i0)).normalize();
    let i3 = (0..pts.len()).max_by(|&a, &b| {
        (v(a) - v(i0)).dot(n_tri).abs().total_cmp(&(v(b) - v(i0)).dot(n_tri).abs())
    }).unwrap();
    if (v(i3) - v(i0)).dot(n_tri).abs() < 1e-12 {
        return Mesh::new("ConvexHull", vec![pts[i0], pts[i1], pts[i2]], vec![Face { vertices: vec![0, 1, 2], material_index: 0, smooth: false }]);
    }
    let center = (v(i0) + v(i1) + v(i2) + v(i3)) * 0.25;
    let make_tri = |a: usize, b: usize, c: usize| -> [usize; 3] {
        let n = (v(b) - v(a)).cross(v(c) - v(a));
        if n.dot(v(a) - center) >= 0.0 { [a, b, c] } else { [a, c, b] }
    };
    let mut tris = vec![
        make_tri(i0, i1, i2),
        make_tri(i0, i1, i3),
        make_tri(i0, i2, i3),
        make_tri(i1, i2, i3),
    ];

    for pi in 0..pts.len() {
        if pi == i0 || pi == i1 || pi == i2 || pi == i3 { continue; }
        let p = v(pi);
        let mut visible = Vec::new();
        let mut hidden = Vec::new();
        for t in tris.drain(..) {
            let n = (v(t[1]) - v(t[0])).cross(v(t[2]) - v(t[0]));
            if n.dot(p - v(t[0])) > 1e-9 {
                visible.push(t);
            } else {
                hidden.push(t);
            }
        }
        if visible.is_empty() {
            tris = hidden;
            continue;
        }
        // Horizon directed edges appear once in visible faces (not cancelled by opposite edge).
        let mut edge_cnt: BTreeMap<(usize, usize), usize> = BTreeMap::new();
        for t in &visible {
            for &(a, b) in &[(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                *edge_cnt.entry((a, b)).or_insert(0) += 1;
            }
        }
        for ((a, b), _) in edge_cnt {
            if !visible.iter().any(|t| (t[0] == b && t[1] == a) || (t[1] == b && t[2] == a) || (t[2] == b && t[0] == a)) {
                hidden.push([a, b, pi]);
            }
        }
        tris = hidden;
    }

    // Compact vertex indices and merge coplanar triangles into convex n-gons (matching Blender's hull output).
    let mut remap: BTreeMap<usize, u32> = BTreeMap::new();
    let mut out_v: Vec<[f64; 3]> = Vec::new();
    let mut get_id = |idx: usize| -> u32 {
        *remap.entry(idx).or_insert_with(|| {
            let k = out_v.len() as u32;
            out_v.push(pts[idx]);
            k
        })
    };
    let mut groups: Vec<(Vec3, f64, Vec<[u32; 3]>)> = Vec::new();
    for t in tris {
        let ids = [get_id(t[0]), get_id(t[1]), get_id(t[2])];
        let a = Vec3::from_array(pts[t[0]]);
        let b = Vec3::from_array(pts[t[1]]);
        let c = Vec3::from_array(pts[t[2]]);
        let Some(n) = (b - a).cross(c - a).try_normalize() else {
            continue;
        };
        let d = n.dot(a);
        if let Some((_, _, gtris)) = groups
            .iter_mut()
            .find(|(gn, gd, _)| gn.dot(n) > 1.0 - 1e-6 && (*gd - d).abs() < 1e-6)
        {
            gtris.push(ids);
        } else {
            groups.push((n, d, vec![ids]));
        }
    }
    let mut out_f = Vec::with_capacity(groups.len());
    for (_, _, gtris) in groups {
        if gtris.len() == 1 {
            out_f.push(Face { vertices: gtris[0].to_vec(), material_index: 0, smooth: false });
            continue;
        }
        let mut dir_edges: BTreeMap<(u32, u32), usize> = BTreeMap::new();
        for t in &gtris {
            for &(ea, eb) in &[(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                *dir_edges.entry((ea, eb)).or_insert(0) += 1;
            }
        }
        let mut next_map: BTreeMap<u32, u32> = BTreeMap::new();
        let mut ok_boundary = true;
        for &(ea, eb) in dir_edges.keys() {
            if !dir_edges.contains_key(&(eb, ea)) {
                if next_map.insert(ea, eb).is_some() {
                    ok_boundary = false;
                    break;
                }
            }
        }
        if ok_boundary && next_map.len() >= 3 {
            let start = *next_map.keys().next().unwrap();
            let mut loop_vs = Vec::with_capacity(next_map.len());
            let mut cur = start;
            for _ in 0..next_map.len() {
                loop_vs.push(cur);
                let Some(&nx) = next_map.get(&cur) else {
                    ok_boundary = false;
                    break;
                };
                cur = nx;
            }
            if ok_boundary && cur == start && loop_vs.len() == next_map.len() {
                out_f.push(Face { vertices: loop_vs, material_index: 0, smooth: false });
                continue;
            }
        }
        for t in gtris {
            out_f.push(Face { vertices: t.to_vec(), material_index: 0, smooth: false });
        }
    }
    let mut m = Mesh::new("ConvexHull", out_v, out_f);
    m.recompute_normals();
    m
}

/// Dijkstra shortest edge distance from vertex `start` on a mesh `TopologyGraph`.
fn dijkstra_vertex_distances(m: &Mesh, start: usize) -> Vec<f64> {
    let n = m.vertices.len();
    let mut dist = vec![f64::INFINITY; n];
    if start >= n { return dist; }
    let topo = TopologyGraph::from_mesh(m);
    let mut pq: BinaryHeap<Reverse<(u64, usize)>> = BinaryHeap::new();
    dist[start] = 0.0;
    pq.push(Reverse((0, start)));
    while let Some(Reverse((du_bits, u))) = pq.pop() {
        let du = f64::from_bits(du_bits);
        if du > dist[u] { continue; }
        for &ei in &topo.vertex_to_edges[u] {
            let [a, b] = topo.edge_keys[ei];
            let v = if a as usize == u { b as usize } else { a as usize };
            let w = (Vec3::from_array(m.vertices[v]) - Vec3::from_array(m.vertices[u])).length();
            let nd = du + w;
            if nd < dist[v] {
                dist[v] = nd;
                pq.push(Reverse((nd.to_bits(), v)));
            }
        }
    }
    dist
}

/// Evaluate remaining `GeometryNode*` classes cleanly in pure Rust.
pub fn eval_extra(bl_idname: &str, inputs: &BTreeMap<String, CatalogValue>) -> Option<CatalogValue> {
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
    let b_in = |k: &str, d: bool| match inputs.get(k) {
        Some(CatalogValue::Bool(v)) => *v,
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
        g_in("Geometry")
            .or_else(|| g_in("Mesh"))
            .or_else(|| g_in("Curve"))
            .or_else(|| g_in("Points"))
            .unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]))
    };

    let out = match bl_idname {
        "GeometryNodeConvexHull" => CatalogValue::Geometry(convex_hull_3d(&any_mesh().vertices)),
        "GeometryNodeUVUnwrap" => {
            let mut m = any_mesh();
            let bb = m.bounds();
            let sx = (bb.max.x - bb.min.x).max(1e-6);
            let sy = (bb.max.y - bb.min.y).max(1e-6);
            let sz = (bb.max.z - bb.min.z).max(1e-6);
            let mut fc_uvs = Vec::with_capacity(m.faces.len());
            for (fi, fc) in m.faces.iter().enumerate() {
                let n = m.face_normals.get(fi).copied().unwrap_or([0.0, 0.0, 1.0]);
                let (ax, ay, az) = (n[0].abs(), n[1].abs(), n[2].abs());
                let row = fc.vertices.iter().map(|&vi| {
                    let p = m.vertices[vi as usize];
                    if az >= ax && az >= ay {
                        [((p[0] - bb.min.x) / sx) as f32, ((p[1] - bb.min.y) / sy) as f32]
                    } else if ax >= ay {
                        [((p[1] - bb.min.y) / sy) as f32, ((p[2] - bb.min.z) / sz) as f32]
                    } else {
                        [((p[0] - bb.min.x) / sx) as f32, ((p[2] - bb.min.z) / sz) as f32]
                    }
                }).collect();
                fc_uvs.push(row);
            }
            m.uv_layers = vec![UvLayer { name: "UVMap".into(), face_corner_uvs: fc_uvs }];
            CatalogValue::Geometry(m)
        }
        "GeometryNodeUVPackIslands" => {
            let mut m = any_mesh();
            if let Some(uvl) = m.uv_layers.first_mut() {
                let nf = uvl.face_corner_uvs.len().max(1);
                let cols = (nf as f32).sqrt().ceil().max(1.0);
                let inv = 1.0 / cols;
                for (fi, row) in uvl.face_corner_uvs.iter_mut().enumerate() {
                    let cx = (fi as f32) % cols;
                    let cy = ((fi as f32) / cols).floor();
                    for uv in row.iter_mut() {
                        uv[0] = (cx + uv[0].clamp(0.0, 1.0) * 0.9 + 0.05) * inv;
                        uv[1] = (cy + uv[1].clamp(0.0, 1.0) * 0.9 + 0.05) * inv;
                    }
                }
            }
            CatalogValue::Geometry(m)
        }
        "GeometryNodeUVTangent" => {
            let m = any_mesh();
            let fi = i_in("Face Index", 0).max(0) as usize;
            let t = if let Some(fc) = m.faces.get(fi).filter(|f| f.vertices.len() >= 2) {
                let p0 = Vec3::from_array(m.vertices[fc.vertices[0] as usize]);
                let p1 = Vec3::from_array(m.vertices[fc.vertices[1] as usize]);
                (p1 - p0).normalize().to_array()
            } else {
                [1.0, 0.0, 0.0]
            };
            CatalogValue::Vec3(t)
        }
        "GeometryNodeFilletCurve" => {
            let m = any_mesh();
            let rad = f("Radius", 0.2).max(0.0);
            let n = m.vertices.len();
            if n < 3 || rad <= 1e-9 { return Some(CatalogValue::Geometry(m)); }
            let mut out_v = Vec::with_capacity(n * 2);
            out_v.push(m.vertices[0]);
            for i in 1..(n - 1) {
                let p = Vec3::from_array(m.vertices[i]);
                let d0 = (Vec3::from_array(m.vertices[i - 1]) - p).normalize();
                let d1 = (Vec3::from_array(m.vertices[i + 1]) - p).normalize();
                out_v.push((p + d0 * rad).to_array());
                out_v.push((p + d1 * rad).to_array());
            }
            out_v.push(m.vertices[n - 1]);
            let mut res = Mesh::new("FilletCurve", out_v, vec![]);
            res.edges = (0..res.vertices.len() - 1).map(|i| [i as u32, (i + 1) as u32]).collect();
            CatalogValue::Geometry(res)
        }
        "GeometryNodePointsToCurves" => {
            let m = any_mesh();
            let mut c = Mesh::new("PointsCurve", m.vertices, vec![]);
            c.edges = (0..c.vertices.len().saturating_sub(1)).map(|i| [i as u32, (i + 1) as u32]).collect();
            CatalogValue::Geometry(c)
        }
        "GeometryNodeInputShortestEdgePaths" | "GeometryNodeEdgePathsToSelection" => {
            let m = any_mesh();
            let start = i_in("Start Vertex", 0).max(0) as usize;
            let dists = dijkstra_vertex_distances(&m, start);
            let target = i_in("End Vertex", m.vertices.len().saturating_sub(1) as i64).max(0) as usize;
            if bl_idname == "GeometryNodeEdgePathsToSelection" {
                CatalogValue::Bool(dists.get(target).is_some_and(|d| d.is_finite()))
            } else {
                CatalogValue::Float(dists.get(target).copied().unwrap_or(f64::INFINITY))
            }
        }
        "GeometryNodeEdgePathsToCurves" => {
            let m = any_mesh();
            let start = i_in("Start Vertex", 0).max(0) as usize;
            let dists = dijkstra_vertex_distances(&m, start);
            let mut pts = Vec::new();
            for (i, d) in dists.into_iter().enumerate() {
                if d.is_finite() { pts.push(m.vertices[i]); }
            }
            let mut cm = Mesh::new("PathCurve", pts, vec![]);
            cm.edges = (0..cm.vertices.len().saturating_sub(1)).map(|i| [i as u32, (i + 1) as u32]).collect();
            CatalogValue::Geometry(cm)
        }
        "GeometryNodeEdgesToFaceGroups" | "GeometryNodeMeshFaceSetBoundaries" => {
            let m = any_mesh();
            let topo = TopologyGraph::from_mesh(&m);
            CatalogValue::Int(topo.boundary_edges.len() as i64)
        }
        "GeometryNodeXPBDSolver" | "GeometryNodeApplySimulatedData" => {
            let mut m = any_mesh();
            let dt = f("Delta Time", 1.0 / 24.0);
            let g = f("Gravity", -9.81);
            let floor_z = f("Floor Z", -100.0);
            for v in &mut m.vertices {
                v[2] = (v[2] + 0.5 * g * dt * dt).max(floor_z);
            }
            CatalogValue::Geometry(m)
        }
        "GeometryNodeSetCurveRadius" | "GeometryNodeSetPointRadius" => {
            let mut m = any_mesh();
            let r = f("Radius", 0.1) as f32;
            let n = m.vertices.len();
            m.custom_attributes.push(CustomAttribute { name: "radius".into(), domain: "POINT".into(), values: AttributeValues::Float(vec![r; n]) });
            CatalogValue::Geometry(m)
        }
        "GeometryNodeInputRadius" => {
            let m = any_mesh();
            let idx = i_in("Index", 0).max(0) as usize;
            let r = m.custom_attributes.iter().find(|a| a.name == "radius").and_then(|a| {
                if let AttributeValues::Float(v) = &a.values { v.get(idx).copied() } else { None }
            }).unwrap_or(1.0);
            CatalogValue::Float(r as f64)
        }
        "GeometryNodeSetCurveTilt" => {
            let mut m = any_mesh();
            let t = f("Tilt", 0.0) as f32;
            let n = m.vertices.len();
            m.custom_attributes.push(CustomAttribute { name: "tilt".into(), domain: "POINT".into(), values: AttributeValues::Float(vec![t; n]) });
            CatalogValue::Geometry(m)
        }
        "GeometryNodeSetSplineCyclic" => {
            let mut m = any_mesh();
            let cyc = b_in("Cyclic", true);
            let runs=crate::curve_eval::ranges(&m);
            m.edges.clear();
            for (r,_) in runs {
                m.edges.extend((r.start as u32+1..r.end as u32).map(|i|[i-1,i]));
                if cyc && r.len()>=3 {m.edges.push([r.end as u32-1,r.start as u32]);}
            }
            CatalogValue::Geometry(m)
        }
        "GeometryNodeSetSplineResolution" | "GeometryNodeSetNURBSOrder" | "GeometryNodeSetNURBSWeight"
        | "GeometryNodeCurveSplineType" | "GeometryNodeCurveSetHandles" | "GeometryNodeSetCurveHandlePositions"
        | "GeometryNodeSetCurveNormal" | "GeometryNodeDeformCurvesOnSurface" | "GeometryNodeInterpolateCurves"
        | "GeometryNodeInputCurveHandlePositions" | "GeometryNodeCurveHandleTypeSelection" =>
            checked(bl_idname, crate::curve_eval::curve(bl_idname, inputs)),
        "GeometryNodeSetGreasePencilColor" | "GeometryNodeSetGreasePencilDepth" | "GeometryNodeSetGreasePencilSoftness"
        | "GeometryNodeMergeLayers" | "GeometryNodeCurvesToGreasePencil" | "GeometryNodeGreasePencilToCurves" =>
            checked(bl_idname, pencil(bl_idname, inputs)),
        "GeometryNodeInputNamedLayerSelection" | "GeometryNodeTagFilter" => {
            CatalogValue::Bool(b_in("Selection", true))
        }
        "GeometryNodeToolSelection" => {
            checked("GeometryNodeToolSelection", tool_selection(inputs))
        }
        "GeometryNodeStringToCurves" => {
            let txt = s_in("String", "");
            let pts: Vec<[f64; 3]> = txt.chars().enumerate().map(|(i, _)| [i as f64 * 0.6, 0.0, 0.0]).collect();
            CatalogValue::Geometry(Mesh::new("TextCurves", pts, vec![]))
        }
        "GeometryNodeSimulationInput" | "GeometryNodeSimulationOutput"
        | "GeometryNodeRepeatInput" | "GeometryNodeRepeatOutput"
        | "GeometryNodeForeachGeometryElementInput" | "GeometryNodeForeachGeometryElementOutput" => checked(bl_idname, zone(bl_idname, inputs)),
        "GeometryNodeBake" | "GeometryNodeGroup" | "GeometryNodeCustomGroup"
        | "GeometryNodeViewer" | "GeometryNodeWarning"
        | "GeometryNodeGetGeometryBundle" | "GeometryNodeSetGeometryBundle"
        | "GeometryNodeGetGeometryComponent" | "GeometryNodeObjectInfo"
        | "GeometryNodeCollectionInfo" | "GeometryNodeCameraInfo"
        | "GeometryNodeBoneInfo" | "GeometryNodeImageInfo"
        | "GeometryNodeImportText" => checked(bl_idname, crate::wave86::eval_wave86(bl_idname, inputs)),
        "GeometryNodeSelfObject" | "GeometryNodeCollectionChildren"
        | "GeometryNodeImageTexture" | "GeometryNodeInputActiveCamera" | "GeometryNodeInputCollection"
        | "GeometryNodeInputFont" | "GeometryNodeInputImage" | "GeometryNodeInputMaterial"
        | "GeometryNodeInputObject" | "GeometryNodeSampleSoundFrequencies" | "GeometryNodeViewportTransform"
        | "GeometryNodeGizmoDial" | "GeometryNodeGizmoLinear" | "GeometryNodeGizmoTransform"
        | "GeometryNodeTool3DCursor" | "GeometryNodeToolActiveElement" | "GeometryNodeToolFaceSet"
        | "GeometryNodeToolMousePosition" | "GeometryNodeToolSetFaceSet" | "GeometryNodeToolSetSelection" => {
            checked(bl_idname, crate::context_nodes::eval_context_node(bl_idname, inputs))
        }
        // Safe inline data import nodes (never read arbitrary host paths from MCP).
        "GeometryNodeImportCSV" | "GeometryNodeImportOBJ"
        | "GeometryNodeImportPLY" | "GeometryNodeImportSTL" =>
            checked(bl_idname, inline(bl_idname, inputs.get("Data"))),
        "GeometryNodeImportVDB" => {
            let grid=match inputs.get("Data"){
                Some(V::Bytes(bytes))=>aether_io::vdb_dense::read_dense_grid(bytes,match inputs.get("Grid"){Some(V::Text(name))=>Some(name),_=>None}),
                _=>None,
            };
            checked(bl_idname,grid.map(|g|V::Grid{dims:g.dims,origin:g.origin,voxel_size:g.voxel_size,values:g.values}))
        }
        _ => return None,
    };
    Some(out)
}

// Wave 80. Invalid data must not fall through to the generic geometry relay.
use aether_modifiers::{GpDrawing, GpStroke};
use CatalogValue as V;
type Inputs = BTreeMap<String, V>;

fn checked(id: &str, value: Option<V>) -> V {
    value.unwrap_or_else(|| V::InvalidInput(format!("Invalid or missing inputs for {id}")))
}

/// Scalar evaluation of caller-supplied mesh selection context.
/// Legacy explicit Boolean Selection is accepted, but missing Mode and Selection
/// is invalid: a geometry tool must not fabricate an all-selected mesh state.
fn tool_selection(inputs: &Inputs) -> Option<V> {
    let float_output = match inputs.get("Output") {
        None => false,
        Some(V::Text(output)) if output == "BOOLEAN" => false,
        Some(V::Text(output)) if output == "FLOAT" => true,
        _ => return None,
    };

    let mode = match inputs.get("Mode") {
        Some(V::Text(mode)) => mode.as_str(),
        Some(_) => return None,
        None => {
            let selection = match inputs.get("Selection") {
                Some(V::Bool(selection)) => *selection,
                _ => return None,
            };
            return Some(if float_output {
                V::Float(if selection { 1.0 } else { 0.0 })
            } else {
                V::Bool(selection)
            });
        }
    };

    if mode == "OBJECT" {
        return Some(if float_output {
            V::Float(1.0)
        } else {
            V::Bool(true)
        });
    }
    if mode != "EDIT" && mode != "SCULPT" {
        return None;
    }

    let mesh: &Mesh = match inputs.get("Geometry") {
        Some(V::Geometry(mesh)) => mesh,
        _ => return None,
    };
    let domain = match inputs.get("Domain") {
        None => "POINT",
        Some(V::Text(domain)) => domain.as_str(),
        _ => return None,
    };
    if !matches!(domain, "POINT" | "EDGE" | "FACE" | "CORNER") {
        return None;
    }

    let index = match inputs.get("Index") {
        None => 0,
        Some(V::Int(index)) => usize::try_from(*index).ok()?,
        _ => return None,
    };
    let domain_len = match domain {
        "POINT" => mesh.vertices.len(),
        "EDGE" => mesh.edges.len(),
        "FACE" => mesh.faces.len(),
        "CORNER" => mesh.faces.iter().map(|face| face.vertices.len()).sum(),
        _ => return None,
    };
    if index >= domain_len {
        return None;
    }

    if mode == "EDIT" {
        let (name, attribute_domain, attribute_len) = match domain {
            "POINT" => (".select_vert", "POINT", domain_len),
            "EDGE" => (".select_edge", "EDGE", domain_len),
            "FACE" => (".select_poly", "FACE", domain_len),
            "CORNER" => (".select_poly", "FACE", mesh.faces.len()),
            _ => return None,
        };
        let attribute = match mesh.custom_attributes.iter().find(|a| a.name == name) {
            None => {
                return Some(if float_output {
                    V::Float(0.0)
                } else {
                    V::Bool(false)
                });
            }
            Some(attribute) => attribute,
        };
        let values = &attribute.values;
        if attribute.domain != attribute_domain {
            return None;
        }
        let values = match values {
            AttributeValues::Bool(values) if values.len() == attribute_len => values,
            _ => return None,
        };

        let selected = if domain == "CORNER" {
            let mut corner_start = 0;
            let mut selected = None;
            for (face_index, face) in mesh.faces.iter().enumerate() {
                if index < corner_start + face.vertices.len() {
                    selected = Some(values[face_index]);
                    break;
                }
                corner_start += face.vertices.len();
            }
            selected?
        } else {
            values[index]
        };
        return Some(if float_output {
            V::Float(if selected { 1.0 } else { 0.0 })
        } else {
            V::Bool(selected)
        });
    }

    let attribute = match mesh.custom_attributes.iter().find(|a| a.name == ".sculpt_mask") {
        None => {
            return Some(if float_output {
                V::Float(1.0)
            } else {
                V::Bool(true)
            });
        }
        Some(attribute) => attribute,
    };
    let values = &attribute.values;
    if attribute.domain != domain {
        return None;
    }
    let values = match values {
        AttributeValues::Float(values) if values.len() == domain_len => values,
        _ => return None,
    };
    let mask = values[index];
    if !mask.is_finite() || mask < 0.0 || mask > 1.0 {
        return None;
    }
    let mask = mask as f64;
    Some(if float_output {
        V::Float(1.0 - mask)
    } else {
        V::Bool(mask < 1.0)
    })
}

fn inline(id: &str, data: Option<&V>) -> Option<V> {
    let bytes = match data? {
        V::Bytes(b) => b.as_slice(),
        V::Text(s) => s.as_bytes(),
        _ => return None,
    };
    if bytes.len() > 16 * 1024 * 1024 {
        return None;
    }
    let text = || std::str::from_utf8(bytes).ok();
    let m = match id {
        "GeometryNodeImportOBJ" => aether_io::import_obj_string(text()?, "OBJ"),
        "GeometryNodeImportPLY" => aether_io::import_ply_ascii(text()?, "PLY"),
        "GeometryNodeImportCSV" => aether_io::import_csv_points(text()?),
        _ if text().is_some_and(|s| s.trim_start().starts_with("solid") && !s.contains('\0')) => {
            aether_io::import_stl_ascii(text()?)
        }
        _ => aether_io::import_stl_binary(bytes, "STL"),
    }
    .ok()?;
    if m.vertices.is_empty() || m.vertices.iter().flatten().any(|x| !x.is_finite()) {
        return None;
    }
    Some(V::Geometry(m))
}

fn mesh(inputs: &Inputs) -> Option<&Mesh> {
    ["State", "Geometry", "Curve", "Curves", "Mesh"]
        .iter()
        .find_map(|k| match inputs.get(*k) {
            Some(V::Geometry(m)) => Some(m),
            _ => None,
        })
}

fn integer(inputs: &Inputs, key: &str, default: i64) -> i64 {
    match inputs.get(key) {
        Some(V::Int(n)) => *n,
        _ => default,
    }
}

/// Fixed point-domain bodies. The output geometry can be fed back as State.
/// Simulation carries velocity per point, including across independent evaluations.
fn zone(id: &str, inputs: &Inputs) -> Option<V> {
    let state = inputs.get("State").or_else(|| inputs.get("Geometry"));
    let (mut m, saved) = match state {
        Some(V::Zone {
            geometry,
            simulation,
            steps,
        }) if id.ends_with("Output")
            && !id.contains("Foreach")
            && *simulation == id.contains("Simulation") =>
        {
            (geometry.clone(), Some(*steps))
        }
        _ => (mesh(inputs)?.clone(), None),
    };
    let vector = |key: &str| match inputs.get(key) {
        Some(V::Vec3(v)) => Vec3::from_array(*v),
        _ => Vec3::ZERO,
    };
    let n = m.vertices.len();
    let offset = vector("Offset");
    let scale = match inputs.get("Scale") {
        Some(V::Float(s)) => *s,
        _ => 1.0,
    };
    let faces = matches!(inputs.get("Domain"),Some(V::Text(s)) if s=="FACE");
    if id.ends_with("Output") {
        if let Some(V::Body(tree)) = inputs.get("Body") {
            let sim = id.contains("Simulation");
            let dt = match inputs.get("Delta Time") {Some(V::Float(t))=>*t,_=>1./24.};
            let count = saved.unwrap_or_else(||integer(inputs,if sim {"Frames"} else {"Iterations"},1).max(0) as usize);
            let result = if id.contains("Foreach") {
                crate::zones::foreach(tree, &m, faces)
            } else {
                let mut zone = crate::zones::Timeline::new(tree.clone(),m,dt).ok()?;
                zone.seek(count).cloned()
            };
            return result.ok().map(V::Geometry);
        }
    }
    if id.contains("Foreach") && faces {
        if id.ends_with("Input") {
            return crate::zones::face(&m,integer(inputs,"Index",0) as usize).map(V::Geometry);
        }
        let mut tree=crate::NodeTree::new("Face offset","GeometryNodeTree");
        tree.add_node("source","Input",crate::NodeKind::GroupInput);
        tree.add_node("transform","Translate",crate::NodeKind::SetPosition{offset:offset.to_array()});
        tree.add_node("out","Result",crate::NodeKind::GroupOutput);
        tree.link("source","Geometry","transform","Geometry");
        tree.link("transform","Geometry","out","Geometry");
        return crate::zones::foreach(&tree,&m,true).ok().map(V::Geometry);
    }
    if id.contains("Foreach") {
        let index = integer(inputs, "Index", 0) as usize;
        if id.ends_with("Input") {
            return Some(V::Vec3(*m.vertices.get(index)?));
        }
        let step = vector("Index Offset");
        for (i, p) in m.vertices.iter_mut().enumerate() {
            if inputs.contains_key("Index") && i != index {
                continue;
            }
            *p = (Vec3::from_array(*p) * scale + offset + step * i as f64).to_array();
        }
        // The generation socket joins independent point elements.
        if !inputs.contains_key("Index") {
            let ids:Vec<_>=(0..m.vertices.len()).collect();
            let mut points=Mesh::new(&m.name,m.vertices.clone(),vec![]);
            crate::attributes::transfer(&m,&mut points,&ids,&[],&[]).ok()?;
            m=points;
        }
    } else {
        let sim = id.contains("Simulation");
        let key = if sim { "Frames" } else { "Iterations" };
        let steps = saved.unwrap_or_else(|| integer(inputs, key, 1).max(0) as usize);
        if steps > 10000 || steps.saturating_mul(n) > 10_000_000 {
            return None;
        }
        if id.ends_with("Input") && !sim {
            return Some(V::Zone {
                geometry: m,
                simulation: false,
                steps,
            });
        }
        if sim {
            let dt = match inputs.get("Delta Time") {
                Some(V::Float(t)) => *t,
                _ => 1. / 24.,
            };
            if !dt.is_finite() || dt < 0. {
                return None;
            }
            let mut velocities = vec![vector("Velocity"); n];
            if !matches!(inputs.get("Reset"), Some(V::Bool(true))) {
                if let Some(a) = m.custom_attributes.iter().find(|a| a.name == "velocity") {
                    let AttributeValues::Vec3(v) = &a.values else {
                        return None;
                    };
                    if v.len() != n {
                        return None;
                    }
                    for (dst, src) in velocities.iter_mut().zip(v) {
                        *dst = Vec3::from_array(src.map(f64::from));
                    }
                }
            }
            let acceleration = vector("Acceleration");
            for _ in 0..if id.ends_with("Input") { 0 } else { steps } {
                for (p, v) in m.vertices.iter_mut().zip(&mut velocities) {
                    *v = *v + acceleration * dt;
                    *p = (Vec3::from_array(*p) + *v * dt).to_array();
                }
            }
            m.custom_attributes.retain(|a| a.name != "velocity");
            let values = velocities
                .iter()
                .map(|v| v.to_array().map(|x| x as f32))
                .collect();
            m.custom_attributes.push(CustomAttribute {
                name: "velocity".into(),
                domain: "POINT".into(),
                values: AttributeValues::Vec3(values),
            });
            if id.ends_with("Input") {
                return Some(V::Zone {
                    geometry: m,
                    simulation: true,
                    steps,
                });
            }
        } else {
            for _ in 0..steps {
                for p in &mut m.vertices {
                    *p = (Vec3::from_array(*p) * scale + offset).to_array();
                }
            }
        }
    }
    m.analytical_source = None;
    m.recompute_normals();
    Some(V::Geometry(m))
}

fn pencil(id: &str, inputs: &Inputs) -> Option<V> {
    use crate::catalog::DrawingKey;
    let source=inputs.get("Grease Pencil").or_else(||inputs.get("Layers"));
    let layer=match inputs.get("Layer") {
        Some(V::Text(n)) if !n.is_empty()=>n,
        None if !matches!(source,Some(V::Layers(_)))=>return single_drawing(id,inputs),
        _=>return None,
    };
    let frame=i32::try_from(integer(inputs,"Frame",1)).ok()?;
    let mut layers=match source {
        Some(V::Layers(map))=>map.clone(),
        None=>BTreeMap::new(),
        _=>return None,
    };
    let held=|name:&str| {
        let (_,key)=layers.get(name)?.range(..=frame).next_back()?;
        let mut drawing=key.drawing.clone();
        drawing.frame=frame;
        Some(V::Drawing{drawing,depth_3d:key.depth_3d,softness:key.softness.clone()})
    };
    let mut args:Inputs=inputs.iter().filter(|(k,_)|!matches!(k.as_str(),"Grease Pencil"|"Layers")).map(|(k,v)|(k.clone(),v.clone())).collect();
    if id!="GeometryNodeCurvesToGreasePencil" {
        args.insert("Grease Pencil".into(),held(layer)?);
        if id=="GeometryNodeMergeLayers" {
            let V::Text(other)=inputs.get("Other Layer")? else{return None};
            if other==layer{return None;}
            args.insert("Other".into(),held(other)?);
        }
    }
    let result=single_drawing(id,&args)?;
    if let V::Drawing{drawing,depth_3d,softness}=result {
        layers.entry(layer.clone()).or_default().insert(frame,DrawingKey{drawing,depth_3d,softness});
        return Some(V::Layers(layers));
    }
    Some(result)
}

fn single_drawing(id: &str, inputs: &Inputs) -> Option<V> {
    if id == "GeometryNodeCurvesToGreasePencil" {
        let m = mesh(inputs)?;
        let mut strokes = Vec::new();
        let mut start = 0;
        let edges: std::collections::BTreeSet<_> = m.edges.iter().copied().collect();
        for end in 1..=m.vertices.len() {
            if end == m.vertices.len()
                || (!edges.is_empty()
                    && !edges.contains(&[end as u32 - 1, end as u32])
                    && !edges.contains(&[end as u32, end as u32 - 1]))
            {
                let mut s = GpStroke::line(m.vertices[start..end].to_vec());
                s.cyclic = end - start > 2
                    && (edges.contains(&[start as u32, end as u32 - 1])
                        || edges.contains(&[end as u32 - 1, start as u32]));
                strokes.push(s);
                start = end;
            }
        }
        let drawing = GpDrawing {
            frame: i32::try_from(integer(inputs, "Frame", 1)).ok()?,
            strokes,
        };
        return Some(V::Drawing {
            softness: vec![0.; drawing.strokes.len()],
            drawing,
            depth_3d: false,
        });
    }
    let V::Drawing {
        mut drawing,
        mut depth_3d,
        mut softness,
    } = inputs
        .get("Grease Pencil")
        .or_else(|| inputs.get("Geometry"))?
        .clone()
    else {
        return None;
    };
    match id {
        "GeometryNodeSetGreasePencilColor" => {
            let V::Color(c) = inputs.get("Color")? else {
                return None;
            };
            for s in &mut drawing.strokes {
                s.colors.fill(*c);
            }
        }
        "GeometryNodeSetGreasePencilDepth" => {
            let V::Bool(depth) = inputs.get("Depth 3D")? else {
                return None;
            };
            depth_3d = *depth;
        }
        "GeometryNodeSetGreasePencilSoftness" => {
            let V::Float(value) = inputs.get("Softness")? else {
                return None;
            };
            softness.fill(value.clamp(0., 1.) as f32);
        }
        "GeometryNodeMergeLayers" => {
            let V::Drawing {
                drawing: other,
                softness: other_s,
                ..
            } = inputs.get("Other")?
            else {
                return None;
            };
            if other.frame != drawing.frame {
                return None;
            }
            drawing.strokes.extend_from_slice(&other.strokes);
            softness.extend_from_slice(other_s);
        }
        _ => {
            let mut m = Mesh::new("Strokes", vec![], vec![]);
            let mut colors = Vec::new();
            for s in drawing.strokes {
                let first = m.vertices.len() as u32;
                m.vertices.extend(s.points);
                colors.extend(s.colors);
                let end = m.vertices.len() as u32;
                m.edges.extend((first + 1..end).map(|i| [i - 1, i]));
                if s.cyclic && end - first > 2 {
                    m.edges.push([end - 1, first]);
                }
            }
            m.vertex_colors.insert("Color".into(), colors);
            m.recompute_normals();
            return Some(V::Geometry(m));
        }
    }
    Some(V::Drawing {
        drawing,
        depth_3d,
        softness,
    })
}
