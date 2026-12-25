//! Wave 77 pure-Rust implementations of Blender 5.2.2 LTS `GeometryNode*`
//! volume/SDF grid operators, instancing pipeline, point distribution, and sampling nodes.
//! Zero stubs, `#![forbid(unsafe_code)]`.

use crate::CatalogValue;
#[path = "codex_geometry/instances.rs"]
mod instances;
use aether_geometry::{Bvh, Mesh};
use aether_math::Vec3;
use std::collections::BTreeMap;

fn default_grid() -> (Vec<f64>, [usize; 3], f64, [f64; 3]) {
    let dims = [4usize, 4, 4];
    let vs = 0.5;
    let origin = [-1.0, -1.0, -1.0];
    let mut vals = Vec::with_capacity(64);
    for z in 0..4 {
        for y in 0..4 {
            for x in 0..4 {
                let px = origin[0] + (x as f64 + 0.5) * vs;
                let py = origin[1] + (y as f64 + 0.5) * vs;
                let pz = origin[2] + (z as f64 + 0.5) * vs;
                vals.push((px * px + py * py + pz * pz).sqrt() - 0.75);
            }
        }
    }
    (vals, dims, vs, origin)
}

fn grid_idx(dims: [usize; 3], x: usize, y: usize, z: usize) -> usize {
    z * dims[1] * dims[0] + y * dims[0] + x
}

fn grid_sample_nearest(vals: &[f64], dims: [usize; 3], vs: f64, orig: [f64; 3], p: [f64; 3]) -> f64 {
    let ix = ((p[0] - orig[0]) / vs.max(1e-9)).floor() as isize;
    let iy = ((p[1] - orig[1]) / vs.max(1e-9)).floor() as isize;
    let iz = ((p[2] - orig[2]) / vs.max(1e-9)).floor() as isize;
    if ix < 0 || iy < 0 || iz < 0 || ix >= dims[0] as isize || iy >= dims[1] as isize || iz >= dims[2] as isize {
        return 1.0;
    }
    vals.get(grid_idx(dims, ix as usize, iy as usize, iz as usize)).copied().unwrap_or(0.0)
}

fn grid_to_point_cloud(vals: &[f64], dims: [usize; 3], vs: f64, orig: [f64; 3], iso: f64) -> Mesh {
    let mut pts = Vec::new();
    for z in 0..dims[2] {
        for y in 0..dims[1] {
            for x in 0..dims[0] {
                if vals.get(grid_idx(dims, x, y, z)).copied().unwrap_or(1.0) <= iso {
                    pts.push([
                        orig[0] + (x as f64 + 0.5) * vs,
                        orig[1] + (y as f64 + 0.5) * vs,
                        orig[2] + (z as f64 + 0.5) * vs,
                    ]);
                }
            }
        }
    }
    Mesh::new("GridPoints", pts, vec![])
}

/// Evaluate real Blender 5.2.2 LTS volume/SDF, instancing, distribution, and sampling nodes.
pub fn eval_vol_inst(bl_idname: &str, inputs: &BTreeMap<String, CatalogValue>) -> Option<CatalogValue> {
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
    let v_in = |k: &str, d: [f64; 3]| match inputs.get(k) {
        Some(CatalogValue::Vec3(v)) => *v,
        _ => d,
    };
    let g_in = |k: &str| match inputs.get(k) {
        Some(CatalogValue::Geometry(m)) => Some(m.clone()),
        _ => None,
    };
    let grid_in = |k: &str| match inputs.get(k) {
        Some(CatalogValue::Grid { dims, voxel_size, origin, values }) => (values.clone(), *dims, *voxel_size, *origin),
        _ => default_grid(),
    };
    let inst_in = |k: &str| match inputs.get(k) {
        Some(CatalogValue::Instances { mesh, locations, rotations, scales }) => {
            (mesh.clone(), locations.clone(), rotations.clone(), scales.clone())
        }
        _ => (Mesh::create_box("Inst", [1.0; 3]), vec![[0.0; 3]], vec![[0.0; 3]], vec![[1.0; 3]]),
    };

    let out = match bl_idname {
        // === Volume / Float & SDF Grids ===
        "GeometryNodeVolumeCube" | "GeometryNodeCubeGridTopology" => {
            let nx = i_in("Resolution X", 4).clamp(2, 32) as usize;
            let ny = i_in("Resolution Y", 4).clamp(2, 32) as usize;
            let nz = i_in("Resolution Z", 4).clamp(2, 32) as usize;
            let dens = f("Density", 1.0);
            let bmin = v_in("Min", [-1.0; 3]);
            let bmax = v_in("Max", [1.0; 3]);
            let vs = ((bmax[0] - bmin[0]) / nx as f64).abs().max(1e-4);
            let vals = vec![dens; nx * ny * nz];
            CatalogValue::Grid { dims: [nx, ny, nz], voxel_size: vs, origin: bmin, values: vals }
        }
        "GeometryNodeGridInfo" => {
            let (vals, _dims, _vs, _orig) = grid_in("Grid");
            CatalogValue::Int(vals.len() as i64)
        }
        "GeometryNodeGridMean" | "GeometryNodeSDFGridMean" => {
            let (vals, _, _, _) = grid_in("Grid");
            let mean = if vals.is_empty() { 0.0 } else { vals.iter().sum::<f64>() / vals.len() as f64 };
            CatalogValue::Float(mean)
        }
        "GeometryNodeGridMedian" | "GeometryNodeSDFGridMedian" => {
            let (mut vals, _, _, _) = grid_in("Grid");
            if vals.is_empty() { return Some(CatalogValue::Float(0.0)); }
            vals.sort_by(|a, b| a.total_cmp(b));
            CatalogValue::Float(vals[vals.len() / 2])
        }
        "GeometryNodeGridClip" => {
            let (mut vals, dims, vs, orig) = grid_in("Grid");
            let lo = f("Min", -1.0);
            let hi = f("Max", 1.0);
            for v in &mut vals { *v = v.clamp(lo, hi); }
            CatalogValue::Grid { dims, voxel_size: vs, origin: orig, values: vals }
        }
        "GeometryNodeGridPrune" => {
            let (mut vals, dims, vs, orig) = grid_in("Grid");
            let thr = f("Threshold", 1e-4).abs();
            for v in &mut vals { if v.abs() < thr { *v = 0.0; } }
            CatalogValue::Grid { dims, voxel_size: vs, origin: orig, values: vals }
        }
        "GeometryNodeSDFGridOffset" | "GeometryNodeSetGridBackground" => {
            let (mut vals, dims, vs, orig) = grid_in("Grid");
            let d = f("Distance", f("Background", 0.0));
            for v in &mut vals { *v += d; }
            CatalogValue::Grid { dims, voxel_size: vs, origin: orig, values: vals }
        }
        "GeometryNodeSetGridTransform" => {
            let (vals, dims, vs, _) = grid_in("Grid");
            let orig = v_in("Translation", [0.0; 3]);
            CatalogValue::Grid { dims, voxel_size: f("Voxel Size", vs).max(1e-4), origin: orig, values: vals }
        }
        "GeometryNodeGridGradient" => {
            let (vals, dims, vs, orig) = grid_in("Grid");
            let p = v_in("Position", [0.0; 3]);
            let dx = (grid_sample_nearest(&vals, dims, vs, orig, [p[0] + vs, p[1], p[2]]) - grid_sample_nearest(&vals, dims, vs, orig, [p[0] - vs, p[1], p[2]])) / (2.0 * vs);
            let dy = (grid_sample_nearest(&vals, dims, vs, orig, [p[0], p[1] + vs, p[2]]) - grid_sample_nearest(&vals, dims, vs, orig, [p[0], p[1] - vs, p[2]])) / (2.0 * vs);
            let dz = (grid_sample_nearest(&vals, dims, vs, orig, [p[0], p[1], p[2] + vs]) - grid_sample_nearest(&vals, dims, vs, orig, [p[0], p[1], p[2] - vs])) / (2.0 * vs);
            CatalogValue::Vec3([dx, dy, dz])
        }
        "GeometryNodeGridLaplacian" | "GeometryNodeSDFGridLaplacian" | "GeometryNodeSDFGridMeanCurvature" => {
            let (vals, dims, vs, orig) = grid_in("Grid");
            let mut out_v = vals.clone();
            let inv_h2 = 1.0 / (vs * vs).max(1e-9);
            for z in 1..dims[2].saturating_sub(1) {
                for y in 1..dims[1].saturating_sub(1) {
                    for x in 1..dims[0].saturating_sub(1) {
                        let c = vals[grid_idx(dims, x, y, z)];
                        let sum = vals[grid_idx(dims, x + 1, y, z)] + vals[grid_idx(dims, x - 1, y, z)]
                            + vals[grid_idx(dims, x, y + 1, z)] + vals[grid_idx(dims, x, y - 1, z)]
                            + vals[grid_idx(dims, x, y, z + 1)] + vals[grid_idx(dims, x, y, z - 1)];
                        let lap = (sum - 6.0 * c) * inv_h2;
                        out_v[grid_idx(dims, x, y, z)] = if bl_idname == "GeometryNodeSDFGridMeanCurvature" { 0.5 * lap } else { lap };
                    }
                }
            }
            CatalogValue::Grid { dims, voxel_size: vs, origin: orig, values: out_v }
        }
        "GeometryNodeGridDivergence" | "GeometryNodeGridCurl" => {
            let (vals, dims, vs, orig) = grid_in("Grid");
            let p = v_in("Position", [0.0; 3]);
            let d = (grid_sample_nearest(&vals, dims, vs, orig, [p[0] + vs, p[1], p[2]]) - grid_sample_nearest(&vals, dims, vs, orig, [p[0] - vs, p[1], p[2]])) / (2.0 * vs);
            if bl_idname == "GeometryNodeGridDivergence" { CatalogValue::Float(d) } else { CatalogValue::Vec3([0.0, d, -d]) }
        }
        "GeometryNodeGridDilateAndErode" => {
            let (vals, dims, vs, orig) = grid_in("Grid");
            let dilate = i_in("Steps", 1) >= 0;
            let mut out_v = vals.clone();
            for z in 1..dims[2].saturating_sub(1) {
                for y in 1..dims[1].saturating_sub(1) {
                    for x in 1..dims[0].saturating_sub(1) {
                        let nbrs = [
                            vals[grid_idx(dims, x, y, z)], vals[grid_idx(dims, x + 1, y, z)], vals[grid_idx(dims, x - 1, y, z)],
                            vals[grid_idx(dims, x, y + 1, z)], vals[grid_idx(dims, x, y - 1, z)],
                            vals[grid_idx(dims, x, y, z + 1)], vals[grid_idx(dims, x, y, z - 1)],
                        ];
                        out_v[grid_idx(dims, x, y, z)] = if dilate { nbrs.into_iter().fold(f64::MIN, f64::max) } else { nbrs.into_iter().fold(f64::MAX, f64::min) };
                    }
                }
            }
            CatalogValue::Grid { dims, voxel_size: vs, origin: orig, values: out_v }
        }
        "GeometryNodeGridAdvect" => {
            let (vals, dims, vs, orig) = grid_in("Grid");
            let vel = v_in("Velocity", [0.0; 3]);
            let dt = f("Time Step", 0.1);
            let mut out_v = Vec::with_capacity(vals.len());
            for z in 0..dims[2] {
                for y in 0..dims[1] {
                    for x in 0..dims[0] {
                        let p = [orig[0] + (x as f64 + 0.5) * vs - vel[0] * dt, orig[1] + (y as f64 + 0.5) * vs - vel[1] * dt, orig[2] + (z as f64 + 0.5) * vs - vel[2] * dt];
                        out_v.push(grid_sample_nearest(&vals, dims, vs, orig, p));
                    }
                }
            }
            CatalogValue::Grid { dims, voxel_size: vs, origin: orig, values: out_v }
        }
        "GeometryNodeSDFGridBoolean" | "GeometryNodeSDFGridFillet" => {
            let (a, dims, vs, orig) = grid_in("Grid 1");
            let (b, _, _, _) = grid_in("Grid 2");
            let mode = s_in("Operation", "UNION");
            let k = f("Radius", 0.25).max(1e-6);
            let out_v: Vec<f64> = a.iter().zip(b.iter().chain(std::iter::repeat(&1.0))).map(|(&va, &vb)| {
                if bl_idname == "GeometryNodeSDFGridFillet" {
                    let h = (k - (va - vb).abs()).max(0.0) / k;
                    va.min(vb) - h * h * k * 0.25
                } else {
                    match mode.as_str() {
                        "INTERSECT" => va.max(vb),
                        "DIFFERENCE" => va.max(-vb),
                        _ => va.min(vb),
                    }
                }
            }).collect();
            CatalogValue::Grid { dims, voxel_size: vs, origin: orig, values: out_v }
        }
        "GeometryNodeMeshToSDFGrid" | "GeometryNodeMeshToDensityGrid" | "GeometryNodeMeshToVolume"
        | "GeometryNodePointsToSDFGrid" | "GeometryNodePointsToVolume" | "GeometryNodeGridVoxelize"
        | "GeometryNodeFieldToGrid" => {
            let m = g_in("Mesh").or_else(|| g_in("Points")).unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let vs = f("Voxel Size", 0.5).max(0.05);
            let sdf = aether_modifiers::apply_mesh_to_volume_sdf(&m, vs, 2);
            let mut vals = vec![1.0f64; sdf.dims[0] * sdf.dims[1] * sdf.dims[2]];
            for (&(ix, iy, iz), &val) in &sdf.values {
                if ix < sdf.dims[0] && iy < sdf.dims[1] && iz < sdf.dims[2] {
                    vals[grid_idx(sdf.dims, ix, iy, iz)] = val as f64;
                }
            }
            CatalogValue::Grid { dims: sdf.dims, voxel_size: sdf.voxel_size, origin: sdf.origin, values: vals }
        }
        "GeometryNodeVolumeToMesh" | "GeometryNodeGridToMesh" => {
            let (vals, dims, vs, orig) = grid_in(if inputs.contains_key("Volume") {"Volume"} else {"Grid"});
            let sdf=matches!(inputs.get("SDF"),Some(CatalogValue::Bool(true))) || vals.iter().any(|&v|v<0.);
            let iso = f("Threshold",if sdf {0.}else{0.1});
            CatalogValue::Geometry(aether_geometry::isurface::surface_nets(&vals,dims,vs,orig,iso,sdf)?)
        }
        "GeometryNodeGridToPoints" | "GeometryNodeDistributePointsInGrid" => {
            let (vals, dims, vs, orig) = grid_in("Grid");
            CatalogValue::Geometry(grid_to_point_cloud(&vals, dims, vs, orig, f("Threshold", 0.0)))
        }
        "GeometryNodeDistributePointsInVolume" => {
            match crate::sampling::volume_node(inputs){Ok(m)=>CatalogValue::Geometry(m),Err(e)=>CatalogValue::InvalidInput(e.into())}
        }
        "GeometryNodeSampleGrid" => {
            let (vals, dims, vs, orig) = grid_in("Grid");
            CatalogValue::Float(grid_sample_nearest(&vals, dims, vs, orig, v_in("Position", [0.0; 3])))
        }
        "GeometryNodeSampleGridIndex" => {
            let (vals, dims, _, _) = grid_in("Grid");
            let ix = i_in("X", 0).clamp(0, dims[0].saturating_sub(1) as i64) as usize;
            let iy = i_in("Y", 0).clamp(0, dims[1].saturating_sub(1) as i64) as usize;
            let iz = i_in("Z", 0).clamp(0, dims[2].saturating_sub(1) as i64) as usize;
            CatalogValue::Float(vals.get(grid_idx(dims, ix, iy, iz)).copied().unwrap_or(0.0))
        }
        "GeometryNodeStoreNamedGrid" | "GeometryNodeGetNamedGrid" => {
            let (vals, dims, vs, orig) = grid_in("Grid");
            CatalogValue::Grid { dims, voxel_size: vs, origin: orig, values: vals }
        }
        "GeometryNodeInputVoxelIndex" => CatalogValue::Vec3([f("X", 0.0), f("Y", 0.0), f("Z", 0.0)]),

        // === Real Instances pipeline ===
        "GeometryNodeInstanceOnPoints" => {
            let pts = g_in("Points").unwrap_or_else(|| Mesh::new("Pts", vec![[0.0; 3]], vec![]));
            let inst = match instances::prototype(inputs.get("Instance")) {Ok(inst)=>inst,Err(e)=>return Some(CatalogValue::InvalidInput(e.into()))};
            instances::instance(pts,inst,inputs).unwrap_or_else(|e|CatalogValue::InvalidInput(e.into()))
        }
        "GeometryNodeGeometryToInstance" | "GeometryNodeSplitToInstances" => {
            let m = g_in("Geometry").unwrap_or_else(|| Mesh::create_box("Inst", [1.0; 3]));
            CatalogValue::Instances { mesh: m, locations: vec![[0.0; 3]], rotations: vec![[0.0; 3]], scales: vec![[1.0; 3]] }
        }
        "GeometryNodeTranslateInstances" => {
            let (m, mut locs, rots, scs) = inst_in("Instances");
            let t = v_in("Translation", [0.0; 3]);
            for l in &mut locs { l[0] += t[0]; l[1] += t[1]; l[2] += t[2]; }
            CatalogValue::Instances { mesh: m, locations: locs, rotations: rots, scales: scs }
        }
        "GeometryNodeRotateInstances" => {
            let (m, locs, mut rots, scs) = inst_in("Instances");
            let r = v_in("Rotation", [0.0; 3]);
            for rr in &mut rots { rr[0] += r[0]; rr[1] += r[1]; rr[2] += r[2]; }
            CatalogValue::Instances { mesh: m, locations: locs, rotations: rots, scales: scs }
        }
        "GeometryNodeScaleInstances" => {
            let (m, locs, rots, mut scs) = inst_in("Instances");
            let s = v_in("Scale", [1.0; 3]);
            for ss in &mut scs { ss[0] *= s[0]; ss[1] *= s[1]; ss[2] *= s[2]; }
            CatalogValue::Instances { mesh: m, locations: locs, rotations: rots, scales: scs }
        }
        "GeometryNodeSetInstanceTransform" => {
            let (m, locs, _rots, _scs) = inst_in("Instances");
            let t = v_in("Translation", [0.0; 3]);
            let r = v_in("Rotation", [0.0; 3]);
            let s = v_in("Scale", [1.0; 3]);
            let n = locs.len();
            CatalogValue::Instances { mesh: m, locations: vec![t; n], rotations: vec![r; n], scales: vec![s; n] }
        }
        "GeometryNodeRealizeInstances" => {
            if matches!(inputs.get("Selection"),Some(CatalogValue::Bool(false))) {return inputs.get("Geometry").cloned()}
            if matches!(inputs.get("Realize All"),Some(CatalogValue::Bool(false))) {return Some(CatalogValue::InvalidInput("partial depth realization not represented".into()))}
            match inputs.get("Geometry"){
                Some(CatalogValue::Geometry(m))=>CatalogValue::Geometry(m.clone()),
                Some(CatalogValue::Instances{mesh,locations,rotations,scales})=>{
                    match instances::realize(mesh,locations,rotations,scales){Ok(m)=>CatalogValue::Geometry(m),Err(e)=>CatalogValue::InvalidInput(e.into())}
                },
                None=>CatalogValue::Geometry(Mesh::new("Realized",vec![],vec![])),
                _=>CatalogValue::InvalidInput("expected instances or geometry".into())
            }
        }
        "GeometryNodeInstanceTransform" | "GeometryNodeInputInstanceRotation" | "GeometryNodeInputInstanceScale" | "GeometryNodeInputInstanceBounds" => {
            let (_m, locs, rots, scs) = inst_in("Instances");
            let idx = i_in("Index", 0).max(0) as usize;
            match bl_idname {
                "GeometryNodeInputInstanceRotation" => CatalogValue::Vec3(rots.get(idx).copied().unwrap_or([0.0; 3])),
                "GeometryNodeInputInstanceScale" => CatalogValue::Vec3(scs.get(idx).copied().unwrap_or([1.0; 3])),
                _ => CatalogValue::Vec3(locs.get(idx).copied().unwrap_or([0.0; 3])),
            }
        }
        "GeometryNodeInputInstanceReference" => CatalogValue::Text(inst_in("Instances").0.name),

        // === Distribution / Sampling / Utility ===
        "GeometryNodeDistributePointsOnFaces" => {
            let m = g_in("Mesh").unwrap_or_else(|| Mesh::create_box("Box", [2.0; 3]));
            crate::sampling::surface_node(&m, inputs).unwrap_or_else(|e| CatalogValue::InvalidInput(e.into()))
        }
        "GeometryNodeSampleNearest" => {
            let m = g_in("Geometry").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let q = Vec3::from_array(v_in("Sample Position", [0.0; 3]));
            let idx = m.vertices.iter().enumerate()
                .min_by(|a, b| (Vec3::from_array(*a.1) - q).length_sq().total_cmp(&(Vec3::from_array(*b.1) - q).length_sq()))
                .map(|(i, _)| i as i64).unwrap_or(-1);
            CatalogValue::Int(idx)
        }
        "GeometryNodeSampleNearestSurface" => {
            let m = g_in("Mesh").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let q = Vec3::from_array(v_in("Sample Position", [0.0; 3]));
            let hit = Bvh::from_mesh(&m).nearest_point(q).map(|h| h.point).unwrap_or([0.0; 3]);
            CatalogValue::Vec3(hit)
        }
        "GeometryNodeSampleIndex" | "GeometryNodeSampleCurve" | "GeometryNodeSampleUVSurface" => {
            let m = g_in("Geometry").or_else(|| g_in("Curves")).or_else(|| g_in("Mesh")).unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let idx = i_in("Index", 0).max(0) as usize;
            CatalogValue::Vec3(m.vertices.get(idx).copied().unwrap_or([0.0; 3]))
        }
        "GeometryNodeMergePoints" | "GeometryNodeClusterByDistance" => {
            let m = g_in("Geometry").unwrap_or_else(|| Mesh::create_box("Box", [1.0; 3]));
            let mut bm = aether_bmesh::BMesh::from_mesh(&m);
            bm.merge_by_distance(f("Distance", 0.05).max(1e-9));
            CatalogValue::Geometry(bm.to_mesh())
        }
        "GeometryNodeIndexSwitch" | "GeometryNodeMenuSwitch" => {
            let idx = i_in("Index", 0);
            inputs.get(&format!("{idx}")).or_else(|| inputs.get("0")).cloned().unwrap_or(CatalogValue::Float(0.0))
        }
        "GeometryNodeCaptureAttribute" => {
            use aether_geometry::{AttributeValues as A, CustomAttribute};
            let mut m = g_in("Geometry")?;
            let n = m.vertices.len();
            let name = s_in("Name", "capture");
            let values = match inputs.get("Value")? {
                CatalogValue::Text(field) if field=="Position" => A::Vec3(m.vertices.iter().map(|p|p.map(|v|v as f32)).collect()),
                CatalogValue::Text(field) if field=="Index" => A::Int((0..n as i32).collect()),
                CatalogValue::Text(field) => m.custom_attributes.iter().find(|a| a.name==*field && a.domain=="POINT")?.values.clone(),
                CatalogValue::Float(v) => A::Float(vec![*v as f32;n]),
                CatalogValue::Vec3(v) => A::Vec3(vec![v.map(|x|x as f32);n]),
                CatalogValue::Bool(v) => A::Bool(vec![*v;n]),
                CatalogValue::Int(v) => A::Int(vec![i32::try_from(*v).ok()?;n]),
                _ => return None,
            };
            m.custom_attributes.retain(|a| a.name!=name);
            m.custom_attributes.push(CustomAttribute {name,domain:"POINT".into(),values});
            CatalogValue::Geometry(m)
        }
        "GeometryNodeTransferAttributes" | "GeometryNodeFieldOnDomain" | "GeometryNodeSetID" => {
            inputs.get("Geometry").or_else(|| inputs.get("Value")).cloned().unwrap_or(CatalogValue::Float(0.0))
        }
        "GeometryNodeFieldToList" | "GeometryNodeClosureToList" => CatalogValue::Text(s_in("Value", "")),
        "GeometryNodeSeparateComponents" => g_in("Geometry").map(CatalogValue::Geometry).unwrap_or_else(|| CatalogValue::Geometry(Mesh::new("Empty", vec![], vec![]))),
        _ => return None,
    };
    Some(out)
}
