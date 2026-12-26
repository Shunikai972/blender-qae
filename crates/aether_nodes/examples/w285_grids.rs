#![forbid(unsafe_code)]
//! Wave 285 differential harness driver for `aether_nodes::w285_grids`.
//! Reads JSON cases from stdin and emits JSON results to stdout.

use aether_geometry::{Face, Mesh};
use aether_math::Mat4;
use aether_nodes::w285_grids::{
    self, BoolGrid, NamedVolume, ScalarGrid, Vec3Grid,
};
use aether_nodes::{eval_blender_node, CatalogValue};
use serde_json::{Map, Value};
use std::collections::BTreeMap;
use std::io::Read;

fn as_f64_3(v: &Value) -> [f64; 3] {
    let a = v.as_array().expect("vec3 array");
    [a[0].as_f64().unwrap(), a[1].as_f64().unwrap(), a[2].as_f64().unwrap()]
}

fn as_i32_3(v: &Value) -> [i32; 3] {
    let a = v.as_array().expect("ivec3 array");
    [a[0].as_i64().unwrap() as i32, a[1].as_i64().unwrap() as i32, a[2].as_i64().unwrap() as i32]
}

fn as_usize_3(v: &Value) -> [usize; 3] {
    let a = v.as_array().expect("uvec3 array");
    [a[0].as_u64().unwrap() as usize, a[1].as_u64().unwrap() as usize, a[2].as_u64().unwrap() as usize]
}

fn as_mat4(v: &Value) -> Mat4 {
    let rows = v.as_array().expect("mat4 rows");
    let mut m = [[0.0f64; 4]; 4];
    for r in 0..4 {
        let row = rows[r].as_array().unwrap();
        for c in 0..4 {
            m[r][c] = row[c].as_f64().unwrap();
        }
    }
    Mat4 { m }
}

fn mat4_to_json(tf: Mat4) -> Value {
    Value::Array(
        (0..4)
            .map(|r| Value::Array((0..4).map(|c| Value::from(tf.m[r][c])).collect()))
            .collect(),
    )
}

fn parse_scalar_grid(v: &Value) -> ScalarGrid {
    let min_coord = as_i32_3(&v["min_coord"]);
    let dims = as_usize_3(&v["dims"]);
    let transform = as_mat4(&v["transform"]);
    let background = v["background"].as_f64().unwrap_or(0.0);
    let n = dims[0] * dims[1] * dims[2];
    let mut values = vec![background; n];
    let mut active = vec![false; n];
    if let Some(arr) = v.get("values").and_then(|x| x.as_array()) {
        for (i, x) in arr.iter().enumerate().take(n) {
            values[i] = x.as_f64().unwrap_or(background);
        }
    }
    if let Some(arr) = v.get("active").and_then(|x| x.as_array()) {
        for (i, x) in arr.iter().enumerate().take(n) {
            active[i] = x.as_bool().unwrap_or(false);
        }
    }
    if let Some(entries) = v.get("entries").and_then(|x| x.as_array()) {
        for e in entries {
            let x = e[0].as_i64().unwrap() as i32 - min_coord[0];
            let y = e[1].as_i64().unwrap() as i32 - min_coord[1];
            let z = e[2].as_i64().unwrap() as i32 - min_coord[2];
            if x >= 0 && y >= 0 && z >= 0 && (x as usize) < dims[0] && (y as usize) < dims[1] && (z as usize) < dims[2] {
                let idx = (z as usize) * dims[1] * dims[0] + (y as usize) * dims[0] + (x as usize);
                values[idx] = e[3].as_f64().unwrap();
                active[idx] = true;
            }
        }
    }
    ScalarGrid { min_coord, dims, transform, background, values, active }
}

fn parse_vec3_grid(v: &Value) -> Vec3Grid {
    let min_coord = as_i32_3(&v["min_coord"]);
    let dims = as_usize_3(&v["dims"]);
    let transform = as_mat4(&v["transform"]);
    let background = v.get("background").map(as_f64_3).unwrap_or([0.0; 3]);
    let n = dims[0] * dims[1] * dims[2];
    let mut values = vec![background; n];
    let mut active = vec![false; n];
    if let Some(entries) = v.get("entries").and_then(|x| x.as_array()) {
        for e in entries {
            let x = e[0].as_i64().unwrap() as i32 - min_coord[0];
            let y = e[1].as_i64().unwrap() as i32 - min_coord[1];
            let z = e[2].as_i64().unwrap() as i32 - min_coord[2];
            if x >= 0 && y >= 0 && z >= 0 && (x as usize) < dims[0] && (y as usize) < dims[1] && (z as usize) < dims[2] {
                let idx = (z as usize) * dims[1] * dims[0] + (y as usize) * dims[0] + (x as usize);
                values[idx] = as_f64_3(&e[3]);
                active[idx] = true;
            }
        }
    }
    Vec3Grid { min_coord, dims, transform, background, values, active }
}

fn parse_bool_grid(v: &Value) -> BoolGrid {
    let min_coord = as_i32_3(&v["min_coord"]);
    let dims = as_usize_3(&v["dims"]);
    let transform = as_mat4(&v["transform"]);
    let n = dims[0] * dims[1] * dims[2];
    BoolGrid {
        min_coord,
        dims,
        transform,
        background: v["background"].as_bool().unwrap_or(false),
        values: v["values"].as_array().map(|a| a.iter().map(|x| x.as_bool().unwrap_or(false)).collect()).unwrap_or_else(|| vec![true; n]),
        active: v["active"].as_array().map(|a| a.iter().map(|x| x.as_bool().unwrap_or(false)).collect()).unwrap_or_else(|| vec![true; n]),
    }
}

fn scalar_grid_to_json(g: &ScalarGrid) -> Value {
    let mut entries = Vec::new();
    for lz in 0..g.dims[2] {
        let z = g.min_coord[2] + lz as i32;
        for ly in 0..g.dims[1] {
            let y = g.min_coord[1] + ly as i32;
            for lx in 0..g.dims[0] {
                let x = g.min_coord[0] + lx as i32;
                let idx = lz * g.dims[1] * g.dims[0] + ly * g.dims[0] + lx;
                if g.active[idx] {
                    entries.push(Value::Array(vec![
                        Value::from(x),
                        Value::from(y),
                        Value::from(z),
                        Value::from(g.values[idx]),
                    ]));
                }
            }
        }
    }
    let mut m = Map::new();
    m.insert("min_coord".into(), Value::Array(g.min_coord.iter().map(|&c| Value::from(c)).collect()));
    m.insert("dims".into(), Value::Array(g.dims.iter().map(|&c| Value::from(c as u64)).collect()));
    m.insert("transform".into(), mat4_to_json(g.transform));
    m.insert("background".into(), Value::from(g.background));
    m.insert("active_count".into(), Value::from(g.active_count() as u64));
    m.insert("entries".into(), Value::Array(entries));
    Value::Object(m)
}

fn vec3_grid_to_json(g: &Vec3Grid) -> Value {
    let mut entries = Vec::new();
    for lz in 0..g.dims[2] {
        let z = g.min_coord[2] + lz as i32;
        for ly in 0..g.dims[1] {
            let y = g.min_coord[1] + ly as i32;
            for lx in 0..g.dims[0] {
                let x = g.min_coord[0] + lx as i32;
                let idx = lz * g.dims[1] * g.dims[0] + ly * g.dims[0] + lx;
                if g.active[idx] {
                    let v = g.values[idx];
                    entries.push(Value::Array(vec![
                        Value::from(x),
                        Value::from(y),
                        Value::from(z),
                        Value::Array(vec![Value::from(v[0]), Value::from(v[1]), Value::from(v[2])]),
                    ]));
                }
            }
        }
    }
    let mut m = Map::new();
    m.insert("min_coord".into(), Value::Array(g.min_coord.iter().map(|&c| Value::from(c)).collect()));
    m.insert("dims".into(), Value::Array(g.dims.iter().map(|&c| Value::from(c as u64)).collect()));
    m.insert("transform".into(), mat4_to_json(g.transform));
    m.insert("entries".into(), Value::Array(entries));
    Value::Object(m)
}

fn bool_grid_to_json(g: &BoolGrid) -> Value {
    let mut m = Map::new();
    m.insert("min_coord".into(), Value::Array(g.min_coord.iter().map(|&c| Value::from(c)).collect()));
    m.insert("dims".into(), Value::Array(g.dims.iter().map(|&c| Value::from(c as u64)).collect()));
    m.insert("transform".into(), mat4_to_json(g.transform));
    m.insert("background".into(), Value::from(g.background));
    m.insert("active_count".into(), Value::from(g.active.iter().filter(|&&a| a).count() as u64));
    Value::Object(m)
}

fn parse_mesh(v: &Value) -> Mesh {
    let verts: Vec<[f64; 3]> = v["verts"].as_array().unwrap().iter().map(as_f64_3).collect();
    let faces: Vec<Vec<u32>> = v["faces"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f.as_array().unwrap().iter().map(|i| i.as_u64().unwrap() as u32).collect())
        .collect();
    let mut m = Mesh::new("Probe", verts, faces.iter().map(|f| Face { vertices: f.clone(), material_index: 0, smooth: false }).collect());
    m.recompute_normals();
    m
}

fn run_case(c: &Value) -> Value {
    let op = c["op"].as_str().unwrap();
    let mut out = Map::new();
    match op {
        "cube_grid_topology" => {
            let g = w285_grids::cube_grid_topology(
                as_f64_3(&c["bounds_min"]),
                as_f64_3(&c["bounds_max"]),
                as_usize_3(&c["res"]),
                as_i32_3(&c["min_coord"]),
            )
            .unwrap();
            return bool_grid_to_json(&g);
        }
        "field_to_grid" => {
            let topo = parse_bool_grid(&c["topo"]);
            let vals: Vec<f64> = c["values"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
            let g = w285_grids::field_to_grid(&topo, &vals, c["background"].as_f64().unwrap_or(0.0));
            return scalar_grid_to_json(&g);
        }
        "volume_cube" => {
            let density: Vec<f64> = c["density"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
            let g = w285_grids::volume_cube(
                &density,
                c["background"].as_f64().unwrap_or(0.0),
                as_f64_3(&c["min"]),
                as_f64_3(&c["max"]),
                as_usize_3(&c["res"]),
            )
            .unwrap();
            return scalar_grid_to_json(&g);
        }
        "grid_info" => {
            let g = parse_scalar_grid(&c["grid"]);
            let (tf, bg) = w285_grids::grid_info(&g);
            out.insert("transform".into(), mat4_to_json(tf));
            out.insert("background".into(), Value::from(bg));
        }
        "set_grid_background" => {
            let g = parse_scalar_grid(&c["grid"]);
            let r = w285_grids::set_grid_background(
                &g,
                c["background"].as_f64().unwrap(),
                c["update_inactive"].as_bool().unwrap_or(false),
            );
            return scalar_grid_to_json(&r);
        }
        "set_grid_transform" => {
            let g = parse_scalar_grid(&c["grid"]);
            let tf = as_mat4(&c["transform"]);
            let (valid, r) = w285_grids::set_grid_transform(&g, tf);
            out.insert("is_valid".into(), Value::from(valid));
            out.insert("grid".into(), scalar_grid_to_json(&r));
        }
        "sample_grid_index" => {
            let g = parse_scalar_grid(&c["grid"]);
            let coords = c["coords"].as_array().unwrap();
            let vals: Vec<Value> = coords
                .iter()
                .map(|p| {
                    let ijk = as_i32_3(p);
                    Value::from(w285_grids::sample_grid_index(&g, ijk[0], ijk[1], ijk[2]))
                })
                .collect();
            out.insert("values".into(), Value::Array(vals));
        }
        "sample_grid" => {
            let g = parse_scalar_grid(&c["grid"]);
            let mode = c["interpolation"].as_str().unwrap_or("TRILINEAR");
            let pts = c["positions"].as_array().unwrap();
            let vals: Vec<Value> = pts
                .iter()
                .map(|p| Value::from(w285_grids::sample_grid(&g, as_f64_3(p), mode)))
                .collect();
            out.insert("values".into(), Value::Array(vals));
        }
        "grid_clip" => {
            let g = parse_scalar_grid(&c["grid"]);
            let r = w285_grids::grid_clip(&g, as_i32_3(&c["min_idx"]), as_i32_3(&c["max_idx"]));
            return scalar_grid_to_json(&r);
        }
        "grid_prune" => {
            let g = parse_scalar_grid(&c["grid"]);
            let (r, tiles) = w285_grids::grid_prune_with_tiles(
                &g,
                c["mode"].as_str().unwrap_or("THRESHOLD"),
                c["threshold"].as_f64().unwrap_or(0.0),
            );
            let mut val = scalar_grid_to_json(&r);
            let t_arr: Vec<Value> = tiles
                .iter()
                .map(|t| {
                    let mut tm = Map::new();
                    tm.insert("origin".into(), Value::Array(t.origin.iter().map(|&c| Value::from(c)).collect()));
                    tm.insert("extent".into(), Value::from(t.extent));
                    tm.insert("value".into(), Value::from(t.value));
                    tm.insert("active".into(), Value::from(t.active));
                    Value::Object(tm)
                })
                .collect();
            val.as_object_mut().unwrap().insert("tiles".into(), Value::Array(t_arr));
            return val;
        }
        "grid_dilate_and_erode" => {
            let g = parse_scalar_grid(&c["grid"]);
            let r = w285_grids::grid_dilate_and_erode(
                &g,
                c["connectivity"].as_str().unwrap_or("FACE"),
                c["steps"].as_i64().unwrap_or(1) as i32,
            );
            return scalar_grid_to_json(&r);
        }
        "grid_mean" => {
            let g = parse_scalar_grid(&c["grid"]);
            let r = w285_grids::grid_mean(
                &g,
                c["width"].as_u64().unwrap_or(1) as usize,
                c["iterations"].as_u64().unwrap_or(1) as usize,
            );
            return scalar_grid_to_json(&r);
        }
        "grid_median" => {
            let g = parse_scalar_grid(&c["grid"]);
            let r = w285_grids::grid_median(
                &g,
                c["width"].as_u64().unwrap_or(1) as usize,
                c["iterations"].as_u64().unwrap_or(1) as usize,
            );
            return scalar_grid_to_json(&r);
        }
        "grid_gradient" => {
            let g = parse_scalar_grid(&c["grid"]);
            return vec3_grid_to_json(&w285_grids::grid_gradient(&g));
        }
        "grid_divergence" => {
            let g = parse_vec3_grid(&c["grid"]);
            return scalar_grid_to_json(&w285_grids::grid_divergence(&g));
        }
        "grid_curl" => {
            let g = parse_vec3_grid(&c["grid"]);
            return vec3_grid_to_json(&w285_grids::grid_curl(&g));
        }
        "grid_laplacian" => {
            let g = parse_scalar_grid(&c["grid"]);
            return scalar_grid_to_json(&w285_grids::grid_laplacian(&g));
        }
        "grid_advect" => {
            let g = parse_scalar_grid(&c["grid"]);
            let vel = parse_vec3_grid(&c["velocity"]);
            let r = w285_grids::grid_advect(
                &g,
                &vel,
                c["time_step"].as_f64().unwrap_or(1.0),
                c["scheme"].as_str().unwrap_or("RK3"),
                c["limiter"].as_str().unwrap_or("CLAMP"),
            );
            return scalar_grid_to_json(&r);
        }
        "grid_voxelize" => {
            let g = parse_scalar_grid(&c["grid"]);
            return scalar_grid_to_json(&w285_grids::grid_voxelize(&g));
        }
        "grid_to_points" => {
            let g = parse_scalar_grid(&c["grid"]);
            let pts = w285_grids::grid_to_points(&g);
            let mut arr = Vec::with_capacity(pts.len());
            for (wp, val, ijk, is_tile, extent) in pts {
                let mut item = Map::new();
                item.insert("pos".into(), Value::Array(vec![Value::from(wp[0]), Value::from(wp[1]), Value::from(wp[2])]));
                item.insert("val".into(), Value::from(val));
                item.insert("ijk".into(), Value::Array(vec![Value::from(ijk[0]), Value::from(ijk[1]), Value::from(ijk[2])]));
                item.insert("is_tile".into(), Value::from(is_tile));
                item.insert("extent".into(), Value::from(extent));
                arr.push(Value::Object(item));
            }
            out.insert("points".into(), Value::Array(arr));
        }
        "grid_to_mesh" => {
            let g = parse_scalar_grid(&c["grid"]);
            let thr = c["threshold"].as_f64().unwrap_or(0.0);
            if let Some(m) = w285_grids::grid_to_mesh(&g, thr) {
                let bb = m.bounds();
                out.insert("verts".into(), Value::from(m.vertices.len() as u64));
                out.insert("faces".into(), Value::from(m.faces.len() as u64));
                out.insert("bounds_min".into(), Value::Array(bb.min.to_array().iter().map(|&x| Value::from(x)).collect()));
                out.insert("bounds_max".into(), Value::Array(bb.max.to_array().iter().map(|&x| Value::from(x)).collect()));
            } else {
                out.insert("verts".into(), Value::from(0));
                out.insert("faces".into(), Value::from(0));
            }
        }
        "distribute_points_in_grid_random" => {
            let g = parse_scalar_grid(&c["grid"]);
            let pts = w285_grids::distribute_points_in_grid(
                &g,
                c["density"].as_f64().unwrap_or(1.0),
                c["seed"].as_u64().unwrap_or(0),
                c["threshold"].as_f64().unwrap_or(0.0),
            );
            out.insert("count".into(), Value::from(pts.len() as u64));
            let mut bmin = [f64::INFINITY; 3];
            let mut bmax = [f64::NEG_INFINITY; 3];
            for p in &pts {
                for k in 0..3 {
                    bmin[k] = bmin[k].min(p[k]);
                    bmax[k] = bmax[k].max(p[k]);
                }
            }
            if !pts.is_empty() {
                out.insert("bounds_min".into(), Value::Array(bmin.iter().map(|&x| Value::from(x)).collect()));
                out.insert("bounds_max".into(), Value::Array(bmax.iter().map(|&x| Value::from(x)).collect()));
            }
        }
        "distribute_points_in_grid_grid" => {
            let g = parse_scalar_grid(&c["grid"]);
            let pts = w285_grids::distribute_points_in_grid_grid_mode(
                &g,
                as_f64_3(&c["spacing"]),
                c["threshold"].as_f64().unwrap_or(0.1),
            );
            let arr: Vec<Value> = pts
                .iter()
                .map(|p| Value::Array(vec![Value::from(p[0]), Value::from(p[1]), Value::from(p[2])]))
                .collect();
            out.insert("points".into(), Value::Array(arr));
        }
        "mesh_to_sdf_grid" => {
            let m = parse_mesh(&c["mesh"]);
            let r = w285_grids::mesh_to_sdf_grid(
                &m,
                c["voxel_size"].as_f64().unwrap_or(0.3),
                c["band_width"].as_i64().unwrap_or(3) as i32,
            );
            return scalar_grid_to_json(&r);
        }
        "mesh_to_density_grid" => {
            let m = parse_mesh(&c["mesh"]);
            let r = w285_grids::mesh_to_density_grid(
                &m,
                c["density"].as_f64().unwrap_or(1.0),
                c["voxel_size"].as_f64().unwrap_or(0.3),
                c["gradient_width"].as_f64().unwrap_or(0.2),
            );
            return scalar_grid_to_json(&r);
        }
        "points_to_sdf_grid" => {
            let pts: Vec<[f64; 3]> = c["points"].as_array().unwrap().iter().map(as_f64_3).collect();
            let radii: Vec<f64> = c["radii"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect();
            let r = w285_grids::points_to_sdf_grid(&pts, &radii, c["voxel_size"].as_f64().unwrap_or(0.3));
            return scalar_grid_to_json(&r);
        }
        "sdf_grid_boolean" => {
            let a = parse_scalar_grid(&c["a"]);
            let b = parse_scalar_grid(&c["b"]);
            let r = w285_grids::sdf_grid_boolean(&a, &b, c["operation"].as_str().unwrap_or("DIFFERENCE"));
            return scalar_grid_to_json(&r);
        }
        "sdf_grid_offset" => {
            let g = parse_scalar_grid(&c["grid"]);
            let r = w285_grids::sdf_grid_offset(&g, c["distance"].as_f64().unwrap_or(0.1));
            return scalar_grid_to_json(&r);
        }
        "sdf_grid_mean" => {
            let g = parse_scalar_grid(&c["grid"]);
            let r = w285_grids::sdf_grid_mean(
                &g,
                c["width"].as_u64().unwrap_or(1) as usize,
                c["iterations"].as_u64().unwrap_or(1) as usize,
            );
            return scalar_grid_to_json(&r);
        }
        "sdf_grid_median" => {
            let g = parse_scalar_grid(&c["grid"]);
            let r = w285_grids::sdf_grid_median(
                &g,
                c["width"].as_u64().unwrap_or(1) as usize,
                c["iterations"].as_u64().unwrap_or(1) as usize,
            );
            return scalar_grid_to_json(&r);
        }
        "sdf_grid_laplacian" => {
            let g = parse_scalar_grid(&c["grid"]);
            let r = w285_grids::sdf_grid_laplacian(&g, c["iterations"].as_u64().unwrap_or(1) as usize);
            return scalar_grid_to_json(&r);
        }
        "sdf_grid_mean_curvature" => {
            let g = parse_scalar_grid(&c["grid"]);
            let r = w285_grids::sdf_grid_mean_curvature(&g, c["iterations"].as_u64().unwrap_or(1) as usize);
            return scalar_grid_to_json(&r);
        }
        "sdf_grid_fillet" => {
            let g = parse_scalar_grid(&c["grid"]);
            let r = w285_grids::sdf_grid_fillet(&g, c["iterations"].as_u64().unwrap_or(1) as usize);
            return scalar_grid_to_json(&r);
        }
        "store_and_get_named_grid" => {
            let mut vol = NamedVolume::new();
            let g = parse_scalar_grid(&c["grid"]);
            let name = c["name"].as_str().unwrap();
            let remove = c["remove"].as_bool().unwrap_or(false);
            w285_grids::store_named_grid(&mut vol, name, g);
            let got = w285_grids::get_named_grid(&mut vol, name, remove);
            let after_remove = w285_grids::get_named_grid(&mut vol, name, false);
            out.insert("found".into(), Value::from(got.is_some()));
            out.insert("remaining_after_op".into(), Value::from(after_remove.is_some()));
            if let Some(gg) = got {
                out.insert("grid".into(), scalar_grid_to_json(&gg));
            }
        }
        "route_smoke" => {
            // Verify eval_blender_node routing for W285 hooks + MeshToVolume/PointsToVolume/VolumeToMesh.
            let mut ct = BTreeMap::new();
            ct.insert("Bounds Min".into(), CatalogValue::Vec3([0.0, 0.0, 0.0]));
            ct.insert("Bounds Max".into(), CatalogValue::Vec3([2.0, 2.0, 2.0]));
            ct.insert("Resolution X".into(), CatalogValue::Int(2));
            ct.insert("Resolution Y".into(), CatalogValue::Int(2));
            ct.insert("Resolution Z".into(), CatalogValue::Int(2));
            let ct_ok = matches!(eval_blender_node("GeometryNodeCubeGridTopology", &ct), Some(CatalogValue::Grid { dims: [2, 2, 2], .. }));

            let mut sg = BTreeMap::new();
            sg.insert("Grid".into(), CatalogValue::Grid { dims: [2, 1, 1], voxel_size: 1.0, origin: [0.0; 3], values: vec![2.0, 6.0] });
            sg.insert("Position".into(), CatalogValue::Vec3([0.5, 0.0, 0.0]));
            sg.insert("Interpolation".into(), CatalogValue::Text("TRILINEAR".into()));
            let sg_val = match eval_blender_node("GeometryNodeSampleGrid", &sg) {
                Some(CatalogValue::Float(x)) => x,
                _ => f64::NAN,
            };

            let mut off = BTreeMap::new();
            off.insert("Grid".into(), CatalogValue::Grid { dims: [1, 1, 1], voxel_size: 0.5, origin: [0.0; 3], values: vec![0.5] });
            off.insert("Distance".into(), CatalogValue::Float(0.2));
            let off_val = match eval_blender_node("GeometryNodeSDFGridOffset", &off) {
                Some(CatalogValue::Grid { values, .. }) => values[0],
                _ => f64::NAN,
            };

            let mut gm = BTreeMap::new();
            gm.insert("Grid".into(), CatalogValue::Grid { dims: [3, 3, 3], voxel_size: 1.0, origin: [0.0; 3], values: vec![1.0; 27] });
            gm.insert("Width".into(), CatalogValue::Int(1));
            gm.insert("Iterations".into(), CatalogValue::Int(1));
            let gm_ok = matches!(eval_blender_node("GeometryNodeGridMean", &gm), Some(CatalogValue::Grid { .. }));
            let gmed_ok = matches!(eval_blender_node("GeometryNodeGridMedian", &gm), Some(CatalogValue::Grid { .. }));
            let sgm_ok = matches!(eval_blender_node("GeometryNodeSDFGridMean", &gm), Some(CatalogValue::Grid { .. }));
            let sgmed_ok = matches!(eval_blender_node("GeometryNodeSDFGridMedian", &gm), Some(CatalogValue::Grid { .. }));

            let m2v = eval_blender_node("GeometryNodeMeshToVolume", &BTreeMap::new());
            let p2v = eval_blender_node("GeometryNodePointsToVolume", &BTreeMap::new());
            let mut v2m_in = BTreeMap::new();
            let m2v_ok = if let Some(ref g) = m2v {
                v2m_in.insert("Volume".into(), g.clone());
                matches!(g, CatalogValue::Grid { .. })
            } else {
                false
            };
            let p2v_ok = matches!(p2v, Some(CatalogValue::Grid { .. }));
            let v2m_ok = matches!(eval_blender_node("GeometryNodeVolumeToMesh", &v2m_in), Some(CatalogValue::Geometry(_)));

            out.insert("cube_grid_topology_routed".into(), Value::from(ct_ok));
            out.insert("sample_grid_trilinear".into(), Value::from(sg_val));
            out.insert("sdf_grid_offset_val".into(), Value::from(off_val));
            out.insert("grid_mean_routed".into(), Value::from(gm_ok));
            out.insert("grid_median_routed".into(), Value::from(gmed_ok));
            out.insert("sdf_grid_mean_routed".into(), Value::from(sgm_ok));
            out.insert("sdf_grid_median_routed".into(), Value::from(sgmed_ok));
            out.insert("mesh_to_volume_routed".into(), Value::from(m2v_ok));
            out.insert("points_to_volume_routed".into(), Value::from(p2v_ok));
            out.insert("volume_to_mesh_routed".into(), Value::from(v2m_ok));
        }
        other => panic!("unknown op: {other}"),
    }
    Value::Object(out)
}

fn main() {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).expect("read stdin");
    let req: Value = serde_json::from_str(&input).expect("parse request json");
    let mut results = Map::new();
    for c in req["cases"].as_array().expect("cases array") {
        let id = c["id"].as_str().expect("case id").to_string();
        results.insert(id, run_case(c));
    }
    let mut root = Map::new();
    root.insert("results".into(), Value::Object(results));
    println!("{}", serde_json::to_string(&Value::Object(root)).expect("serialize"));
}
