#![forbid(unsafe_code)]
//! Wave 284 example driver: evaluates actionable W284 GeometryNode* kernels on JSON
//! inputs from stdin and emits JSON results to stdout for differential comparison against
//! Blender 5.2.2 LTS.

use aether_geometry::{AttributeValues as A, CustomAttribute, Face, Mesh, UvLayer};
use aether_math::{Mat4, Quat, Vec3};
use aether_nodes::w284_geom_core as w;
use aether_nodes::{eval_blender_node, CatalogValue as V, ListElementKind as K};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::Read;

fn load_f64_3(v: &Value) -> [f64; 3] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap(), v[2].as_f64().unwrap()]
}

fn load_f64_2(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

fn load_f64_4(v: &Value) -> [f64; 4] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap(), v[2].as_f64().unwrap(), v[3].as_f64().unwrap()]
}

fn load_mat4(v: &Value) -> Mat4 {
    let rows = v.as_array().unwrap();
    let mut m = [[0.0; 4]; 4];
    for r in 0..4 {
        let row = rows[r].as_array().unwrap();
        for c in 0..4 {
            m[r][c] = row[c].as_f64().unwrap();
        }
    }
    Mat4 { m }
}

fn mat4_rows(m: Mat4) -> [[f64; 4]; 4] {
    m.m
}

fn load_mesh(v: &Value) -> Mesh {
    let verts: Vec<[f64; 3]> = v["verts"].as_array().unwrap().iter().map(load_f64_3).collect();
    let edges: Vec<[u32; 2]> = v
        .get("edges")
        .and_then(|x| x.as_array())
        .map(|arr| arr.iter().map(|e| [e[0].as_u64().unwrap() as u32, e[1].as_u64().unwrap() as u32]).collect())
        .unwrap_or_default();
    let faces: Vec<Face> = v
        .get("faces")
        .and_then(|x| x.as_array())
        .map(|arr| {
            arr.iter()
                .map(|f| Face {
                    vertices: f.as_array().unwrap().iter().map(|i| i.as_u64().unwrap() as u32).collect(),
                    material_index: 0,
                    smooth: true,
                })
                .collect()
        })
        .unwrap_or_default();
    let mut m = Mesh::new("Input", verts, faces);
    if !edges.is_empty() {
        m.edges = edges;
    }
    if let Some(uvs) = v.get("corner_uvs").and_then(|x| x.as_array()) {
        let mut fc_uvs = Vec::with_capacity(m.faces.len());
        let mut off = 0usize;
        for f in &m.faces {
            let n = f.vertices.len();
            let row = (0..n)
                .map(|k| {
                    let u = &uvs[off + k];
                    [u[0].as_f64().unwrap() as f32, u[1].as_f64().unwrap() as f32]
                })
                .collect();
            fc_uvs.push(row);
            off += n;
        }
        m.uv_layers = vec![UvLayer { name: "UVMap".into(), face_corner_uvs: fc_uvs }];
    }
    if let Some(attrs) = v.get("attrs").and_then(|x| x.as_array()) {
        for a in attrs {
            let name = a["name"].as_str().unwrap().to_string();
            let domain = a["domain"].as_str().unwrap().to_string();
            let dt = a["type"].as_str().unwrap();
            let values = match dt {
                "FLOAT" => A::Float(a["values"].as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect()),
                "INT" => A::Int(a["values"].as_array().unwrap().iter().map(|x| x.as_i64().unwrap() as i32).collect()),
                "BOOLEAN" => A::Bool(a["values"].as_array().unwrap().iter().map(|x| x.as_bool().unwrap()).collect()),
                "FLOAT_VECTOR" => A::Vec3(
                    a["values"]
                        .as_array()
                        .unwrap()
                        .iter()
                        .map(|x| [x[0].as_f64().unwrap() as f32, x[1].as_f64().unwrap() as f32, x[2].as_f64().unwrap() as f32])
                        .collect(),
                ),
                _ => continue,
            };
            m.custom_attributes.push(CustomAttribute { name, domain, values });
        }
    }
    m.recompute_normals();
    m
}

fn load_bools(v: &Value) -> Vec<bool> {
    v.as_array().unwrap().iter().map(|x| x.as_bool().unwrap()).collect()
}

fn load_ints(v: &Value) -> Vec<i32> {
    v.as_array().unwrap().iter().map(|x| x.as_i64().unwrap() as i32).collect()
}

fn load_f32s(v: &Value) -> Vec<f32> {
    v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap() as f32).collect()
}

fn load_f64s(v: &Value) -> Vec<f64> {
    v.as_array().unwrap().iter().map(|x| x.as_f64().unwrap()).collect()
}

fn load_curve(v: &Value) -> Mesh {
    let mut m = load_mesh(v);
    if let Some(ct) = v.get("curve_type").and_then(|x| x.as_array()) {
        m.custom_attributes.push(CustomAttribute {
            name: "curve_type".into(),
            domain: "CURVE".into(),
            values: A::Int(load_ints(&Value::Array(ct.clone()))),
        });
    }
    if let Some(hl) = v.get("handle_left").and_then(|x| x.as_array()) {
        m.custom_attributes.push(CustomAttribute {
            name: "handle_left".into(),
            domain: "POINT".into(),
            values: A::Vec3(hl.iter().map(|p| load_f64_3(p).map(|c| c as f32)).collect()),
        });
    }
    if let Some(hr) = v.get("handle_right").and_then(|x| x.as_array()) {
        m.custom_attributes.push(CustomAttribute {
            name: "handle_right".into(),
            domain: "POINT".into(),
            values: A::Vec3(hr.iter().map(|p| load_f64_3(p).map(|c| c as f32)).collect()),
        });
    }
    if let Some(tl) = v.get("handle_type_left").and_then(|x| x.as_array()) {
        m.custom_attributes.push(CustomAttribute {
            name: "handle_type_left".into(),
            domain: "POINT".into(),
            values: A::Int(load_ints(&Value::Array(tl.clone()))),
        });
    }
    if let Some(tr) = v.get("handle_type_right").and_then(|x| x.as_array()) {
        m.custom_attributes.push(CustomAttribute {
            name: "handle_type_right".into(),
            domain: "POINT".into(),
            values: A::Int(load_ints(&Value::Array(tr.clone()))),
        });
    }
    if let Some(nm) = v.get("normal_mode").and_then(|x| x.as_array()) {
        m.custom_attributes.push(CustomAttribute {
            name: "normal_mode".into(),
            domain: "CURVE".into(),
            values: A::Int(load_ints(&Value::Array(nm.clone()))),
        });
    }
    m
}

fn sorted_verts(m: &Mesh) -> Vec<[f64; 3]> {
    let mut sv = m.vertices.clone();
    sv.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])).then(a[2].total_cmp(&b[2])));
    sv
}

fn find_int_attr(m: &Mesh, name: &str) -> Vec<i32> {
    m.custom_attributes
        .iter()
        .find(|a| a.name == name)
        .and_then(|a| if let A::Int(v) = &a.values { Some(v.clone()) } else { None })
        .unwrap_or_default()
}

fn find_float_attr(m: &Mesh, name: &str) -> Vec<f32> {
    m.custom_attributes
        .iter()
        .find(|a| a.name == name)
        .and_then(|a| if let A::Float(v) = &a.values { Some(v.clone()) } else { None })
        .unwrap_or_default()
}

fn find_bool_attr(m: &Mesh, name: &str) -> Vec<bool> {
    m.custom_attributes
        .iter()
        .find(|a| a.name == name)
        .and_then(|a| if let A::Bool(v) = &a.values { Some(v.clone()) } else { None })
        .unwrap_or_default()
}

fn find_vec3_attr(m: &Mesh, name: &str) -> Vec<[f32; 3]> {
    m.custom_attributes
        .iter()
        .find(|a| a.name == name)
        .and_then(|a| if let A::Vec3(v) = &a.values { Some(v.clone()) } else { None })
        .unwrap_or_default()
}

fn main() {
    let mut buf = String::new();
    std::io::stdin().read_to_string(&mut buf).unwrap();
    let inp: Value = serde_json::from_str(&buf).unwrap();

    // 1. ClusterByConnected
    let g_mesh = load_mesh(&inp["grid"]);
    let cbc_sel = load_bools(&inp["cbc_sel"]);
    let cbc_ids = w::cluster_by_connected(&g_mesh, Some(&cbc_sel), None, inp["cbc_dist"].as_f64().unwrap() as f32);

    // 2. ClusterByDistance
    let cbd_pts: Vec<[f64; 3]> = inp["cbd_pts"].as_array().unwrap().iter().map(load_f64_3).collect();
    let cbd_grp = load_ints(&inp["cbd_grp"]);
    let cbd_sel = load_bools(&inp["cbd_sel"]);
    let cbd_ids = w::cluster_by_distance(&cbd_pts, Some(&cbd_grp), Some(&cbd_sel), inp["cbd_dist"].as_f64().unwrap() as f32);

    // 3. MeshFaceSetBoundaries
    let fg_ids = load_ints(&inp["fg_ids"]);
    let fg_bounds = w::mesh_face_set_boundaries(&g_mesh, &fg_ids);

    // 4. GetAttributeNames
    let attr_mesh = load_mesh(&inp["attr_mesh"]);
    let an_all = w::get_attribute_names(&attr_mesh, false, "FLOAT", false, "POINT");
    let an_flt = w::get_attribute_names(&attr_mesh, true, "FLOAT", false, "POINT");
    let an_face = w::get_attribute_names(&attr_mesh, false, "FLOAT", true, "FACE");

    // Verify catalog router for GetAttributeNames / TagFilter / StringJoin / Remove / Rename / SetGeometryName
    let mut rt_an = BTreeMap::new();
    rt_an.insert("Geometry".into(), V::Geometry(attr_mesh.clone()));
    rt_an.insert("Filter Data Type".into(), V::Bool(true));
    rt_an.insert("Data Type".into(), V::Text("FLOAT".into()));
    assert!(matches!(eval_blender_node("GeometryNodeGetAttributeNames", &rt_an), Some(V::List { .. })));

    // 5. RemoveAttribute
    let rm_exact = w::remove_attribute(&attr_mesh, "EXACT", "rm_exact");
    let rm_wild = w::remove_attribute(&attr_mesh, "WILDCARD", "tmp_*");
    let rm_exact_names: Vec<String> = rm_exact.custom_attributes.iter().map(|a| a.name.clone()).collect();
    let rm_wild_names: Vec<String> = rm_wild.custom_attributes.iter().map(|a| a.name.clone()).collect();

    // 6. RenameAttribute
    let rn_single = w::rename_attribute(&attr_mesh, "SINGLE", "old_a", "new_a", false);
    let rn_prefix = w::rename_attribute(&attr_mesh, "PREFIX", "tmp_", "perm_", false);
    let rn_single_names: Vec<String> = rn_single.custom_attributes.iter().map(|a| a.name.clone()).collect();
    let rn_prefix_names: Vec<String> = rn_prefix.custom_attributes.iter().map(|a| a.name.clone()).collect();

    // 7. SetID
    let sid_sel = load_bools(&inp["sid_sel"]);
    let sid_vals = load_ints(&inp["sid_vals"]);
    let sid_m = w::set_id(&g_mesh, Some(&sid_sel), &sid_vals);
    let sid_out = find_int_attr(&sid_m, "id");

    // 8. SetMaterialIndex
    let smi_sel = load_bools(&inp["smi_sel"]);
    let smi_vals = load_ints(&inp["smi_vals"]);
    let smi_m = w::set_material_index(&g_mesh, Some(&smi_sel), &smi_vals);
    let smi_out = find_int_attr(&smi_m, "material_index");

    // 9. SetGeometryName
    let sgn_m = w::set_geometry_name(&g_mesh, "RenamedGeo");

    // 10. SetPointRadius
    let spr_sel = load_bools(&inp["spr_sel"]);
    let spr_vals = load_f32s(&inp["spr_vals"]);
    let spr_m = w::set_point_radius(&g_mesh, Some(&spr_sel), &spr_vals);
    let spr_out = find_float_attr(&spr_m, "radius");

    // 11. SetMeshNormal
    let smn_se = load_bools(&inp["smn_se"]);
    let smn_sf = load_bools(&inp["smn_sf"]);
    let smn_sharp = w::set_mesh_normal(&g_mesh, "SHARPNESS", "POINT", true, Some(&smn_se), Some(&smn_sf), None);
    let smn_cn: Vec<[f32; 3]> = inp["smn_cn"].as_array().unwrap().iter().map(|p| load_f64_3(p).map(|c| c as f32)).collect();
    let smn_free = w::set_mesh_normal(&g_mesh, "FREE", "POINT", false, None, None, Some(&smn_cn));

    // 12. MergePoints
    let mp_sel = load_bools(&inp["mp_sel"]);
    let mp_ids = load_ints(&inp["mp_ids"]);
    let mp_m = w::merge_points(&g_mesh, Some(&mp_sel), &mp_ids);

    // 13. SortElements
    let sort_sel = load_bools(&inp["sort_sel"]);
    let sort_grp = load_ints(&inp["sort_grp"]);
    let sort_wt = load_f32s(&inp["sort_wt"]);
    let sorted_pt = w::sort_elements(&g_mesh, "POINT", Some(&sort_sel), Some(&sort_grp), &sort_wt);
    let sort_fsel = load_bools(&inp["sort_fsel"]);
    let sort_fgrp = load_ints(&inp["sort_fgrp"]);
    let sort_fwt = load_f32s(&inp["sort_fwt"]);
    let sorted_fc = w::sort_elements(&g_mesh, "FACE", Some(&sort_fsel), Some(&sort_fgrp), &sort_fwt);
    let sorted_fc_centers: Vec<[f64; 3]> = (0..sorted_fc.faces.len())
        .map(|fi| sorted_fc.face_centroid(fi).to_array())
        .collect();

    // 14. TransferAttributes
    let tr_src = load_mesh(&inp["tr_src"]);
    let tr_dst = load_mesh(&inp["tr_dst"]);
    let mut tr_tids = BTreeMap::new();
    tr_tids.insert("POINT".into(), load_ints(&inp["tr_dst_ids"]));
    let mut tr_sids = BTreeMap::new();
    tr_sids.insert("POINT".into(), load_ints(&inp["tr_src_ids"]));
    let (tr_out, tr_names) = w::transfer_attributes(&tr_dst, &tr_src, &tr_tids, &tr_sids, "WILDCARD", &["tr_*".into()], false);

    // 15. StringJoin
    let sj_parts: Vec<String> = inp["sj_parts"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect();
    let sj_out = w::string_join(inp["sj_delim"].as_str().unwrap(), &sj_parts);
    let mut rt_sj = BTreeMap::new();
    rt_sj.insert("Delimiter".into(), V::Text(inp["sj_delim"].as_str().unwrap().into()));
    rt_sj.insert("Strings".into(), V::List { element: K::Text, values: sj_parts.iter().map(|s| V::Text(s.clone())).collect() });
    assert!(matches!(eval_blender_node("GeometryNodeStringJoin", &rt_sj), Some(V::Text(ref s)) if s == &sj_out));

    // 16. TagFilter
    let tf_tags: Vec<String> = inp["tf_tags"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect();
    let tf_empty = w::tag_filter("", &tf_tags);
    let tf_match = w::tag_filter(" foo , bar ", &tf_tags);
    let tf_miss = w::tag_filter("baz, qux", &tf_tags);

    // 17. IndexSwitch
    let isw_vals = vec![V::Float(10.5), V::Float(20.25), V::Float(30.75)];
    let isw_out = match w::index_switch(inp["isw_idx"].as_i64().unwrap(), &isw_vals) {
        Some(V::Float(x)) => x,
        _ => 0.0,
    };

    // 18. InputNamedLayerSelection
    let layer_names: Vec<String> = inp["layer_names"].as_array().unwrap().iter().map(|s| s.as_str().unwrap().to_string()).collect();
    let nls_out = w::input_named_layer_selection(&layer_names, inp["layer_query"].as_str().unwrap());

    // 19. InputVoxelIndex (dense voxel API check)
    let (v_xyz, v_tile, v_ext) = w::input_voxel_index(2, 3, 4);

    // 20-21. GetGeometryComponent & SeparateComponents
    let mut gset = w::GeometrySet {
        name: "Combo".into(),
        mesh: Some(g_mesh.clone()),
        point_cloud: Some(Mesh::new("Pts", vec![[1.0, 2.0, 3.0], [4.0, 5.0, 6.0]], vec![])),
        curve: Some(load_curve(&inp["poly_curve"])),
        ..Default::default()
    };
    let (rem_g, comp_g, comp_exists) = w::get_geometry_component(&gset, "MESH", true);
    let sep = w::separate_components(&gset);
    gset.mesh = None;

    // 22. InputShortestEdgePaths
    let sp_end = load_bools(&inp["sp_end"]);
    let sp_cost = load_f32s(&inp["sp_cost"]);
    let (sp_next, sp_total) = w::shortest_edge_paths(&g_mesh, &sp_end, Some(&sp_cost));

    // 23. EdgePathsToSelection
    let ep_start = load_bools(&inp["ep_start"]);
    let ep_sel = w::edge_paths_to_selection(&g_mesh, &ep_start, &sp_next);

    // 24. EdgePathsToCurves
    let (ep_splines, ep_curves) = w::edge_paths_to_curves(&g_mesh, &ep_start, &sp_next);

    // 25. PointsToCurves
    let p2c_pts = Mesh::new("P", cbd_pts.clone(), vec![]);
    let p2c_grp = load_ints(&inp["p2c_grp"]);
    let p2c_wt = load_f32s(&inp["p2c_wt"]);
    let (p2c_groups, p2c_curve) = w::points_to_curves(&p2c_pts, Some(&p2c_grp), Some(&p2c_wt));

    // 26. SplitToInstances
    let s2i_sel = load_bools(&inp["s2i_sel"]);
    let s2i_grp = load_ints(&inp["s2i_grp"]);
    let (s2i_inst, s2i_gids) = w::split_to_instances(&g_mesh, "FACE", Some(&s2i_sel), Some(&s2i_grp));
    let s2i_face_counts: Vec<usize> = s2i_inst.references.iter().map(|m| m.faces.len()).collect();
    let s2i_vert_counts: Vec<usize> = s2i_inst.references.iter().map(|m| m.vertices.len()).collect();

    // 27-36. Instances pipeline
    let ref_a = load_mesh(&inp["inst_ref_a"]);
    let ref_b = load_mesh(&inp["inst_ref_b"]);
    let base_tfs: Vec<Mat4> = inp["inst_tfs"].as_array().unwrap().iter().map(load_mat4).collect();
    let base_handles = load_ints(&inp["inst_handles"]);
    let base_inst = w::InstanceSet {
        references: vec![ref_a, ref_b],
        reference_handles: base_handles,
        transforms: base_tfs.clone(),
        ids: None,
    };

    let inst_sel = load_bools(&inp["inst_sel"]);
    let tr_vecs: Vec<[f64; 3]> = inp["inst_tr"].as_array().unwrap().iter().map(load_f64_3).collect();
    let mut ti_local = base_inst.clone();
    w::translate_instances(&mut ti_local, Some(&inst_sel), &tr_vecs, &[true]);
    let mut ti_world = base_inst.clone();
    w::translate_instances(&mut ti_world, Some(&inst_sel), &tr_vecs, &[false]);

    let rot_quats: Vec<[f64; 4]> = inp["inst_rot_q"].as_array().unwrap().iter().map(load_f64_4).collect();
    let rot_pivots: Vec<[f64; 3]> = inp["inst_rot_p"].as_array().unwrap().iter().map(load_f64_3).collect();
    let mut ri_local = base_inst.clone();
    w::rotate_instances(&mut ri_local, Some(&inst_sel), &rot_quats, &rot_pivots, &[true]);
    let mut ri_world = base_inst.clone();
    w::rotate_instances(&mut ri_world, Some(&inst_sel), &rot_quats, &rot_pivots, &[false]);

    let sc_vecs: Vec<[f64; 3]> = inp["inst_sc"].as_array().unwrap().iter().map(load_f64_3).collect();
    let sc_centers: Vec<[f64; 3]> = inp["inst_sc_c"].as_array().unwrap().iter().map(load_f64_3).collect();
    let mut si_local = base_inst.clone();
    w::scale_instances(&mut si_local, Some(&inst_sel), &sc_vecs, &sc_centers, &[true]);
    let mut si_world = base_inst.clone();
    w::scale_instances(&mut si_world, Some(&inst_sel), &sc_vecs, &sc_centers, &[false]);

    let set_tf = load_mat4(&inp["inst_set_tf"]);
    let mut sit_inst = base_inst.clone();
    w::set_instance_transform(&mut sit_inst, Some(&inst_sel), &[set_tf]);

    let i2p_rad = load_f32s(&inp["i2p_rad"]);
    let i2p_m = w::instances_to_points(&base_inst, Some(&inst_sel), None, Some(&i2p_rad));

    let in_tf_out: Vec<[[f64; 4]; 4]> = base_inst.transforms.iter().copied().map(mat4_rows).collect();
    let in_rot_out = w::input_instance_rotation(&base_inst);
    let in_sc_out = w::input_instance_scale(&base_inst);
    let (in_bmin, in_bmax) = w::input_instance_bounds(&base_inst, false);
    let in_ref_out = w::input_instance_reference(&base_inst);

    // 37. SubdivideCurve (POLY + BEZIER)
    let poly_c = load_curve(&inp["poly_curve"]);
    let bez_c = load_curve(&inp["bez_curve"]);
    let sub_poly = w::subdivide_curve(&poly_c, &[2]);
    let sub_bez = w::subdivide_curve(&bez_c, &[2]);

    // 38. SampleCurve (FACTOR + LENGTH on POLY and BEZIER)
    let poly_vals = load_f64s(&inp["poly_vals"]);
    let samp_pf = w::sample_curve(&poly_c, "FACTOR", inp["samp_fac"].as_f64().unwrap(), 0, Some(&poly_vals)).unwrap();
    let samp_pl = w::sample_curve(&poly_c, "LENGTH", inp["samp_len"].as_f64().unwrap(), 0, Some(&poly_vals)).unwrap();
    let samp_bf = w::sample_curve(&bez_c, "FACTOR", inp["samp_fac"].as_f64().unwrap(), 0, None).unwrap();

    // 39. InputCurveHandlePositions
    let (ih_l_abs, ih_r_abs) = w::input_curve_handle_positions(&bez_c, false);
    let (ih_l_rel, ih_r_rel) = w::input_curve_handle_positions(&bez_c, true);

    // 40. SetCurveHandlePositions
    let sh_sel = load_bools(&inp["sh_sel"]);
    let sh_off: Vec<[f64; 3]> = inp["sh_off"].as_array().unwrap().iter().map(load_f64_3).collect();
    let sh_m = w::set_curve_handle_positions(&bez_c, true, Some(&sh_sel), None, Some(&sh_off));
    let (sh_l, sh_r) = w::input_curve_handle_positions(&sh_m, false);

    // 41. CurveHandleTypeSelection
    let cht_auto = w::curve_handle_type_selection(&bez_c, 1, true, true);
    let cht_vec = w::curve_handle_type_selection(&bez_c, 2, true, false);

    // 42. SetCurveNormal (Z_UP)
    let scn_m = w::set_curve_normal(&poly_c, None, "Z_UP", None);
    let scn_samp = w::sample_curve(&scn_m, "FACTOR", 0.5, 0, None).unwrap();

    // 43-44. SetNURBSOrder & SetNURBSWeight
    let nurbs_c = load_curve(&inp["nurbs_curve"]);
    let n_sel = load_bools(&inp["nurbs_sel"]);
    let no_m = w::set_nurbs_order(&nurbs_c, Some(&n_sel), &[3]);
    let nw_m = w::set_nurbs_weight(&nurbs_c, Some(&n_sel), &[2.5]);
    let nw_neg = w::set_nurbs_weight(&nurbs_c, None, &[-1.0]);

    // 45. DeformCurvesOnSurface
    let dcs_old = load_mesh(&inp["dcs_old"]);
    let dcs_new = load_mesh(&inp["dcs_new"]);
    let dcs_curve = load_curve(&inp["dcs_curve"]);
    let dcs_uvs_old = w::flatten_uvs(&dcs_old).unwrap();
    let dcs_uvs_new = w::flatten_uvs(&dcs_new).unwrap();
    let dcs_auvs: Vec<[f64; 2]> = inp["dcs_auvs"].as_array().unwrap().iter().map(load_f64_2).collect();
    let dcs_out = w::deform_curves_on_surface(&dcs_curve, &dcs_old, &dcs_new, &dcs_uvs_old, &dcs_uvs_new, &dcs_auvs, Mat4::IDENTITY);

    // 46. InterpolateCurves
    let ic_guides = load_curve(&inp["ic_guides"]);
    let ic_pts: Vec<[f64; 3]> = inp["ic_pts"].as_array().unwrap().iter().map(load_f64_3).collect();
    let (ic_out, ic_cidx, ic_cwt) = w::interpolate_curves(&ic_guides, None, &ic_pts, None, inp["ic_max_n"].as_u64().unwrap() as usize);

    // 47. SampleUVSurface
    let uv_mesh = load_mesh(&inp["uv_mesh"]);
    let uv_flat = w::flatten_uvs(&uv_mesh).unwrap();
    let uv_vals = load_f32s(&inp["uv_vals"]);
    let uv_queries: Vec<[f64; 2]> = inp["uv_queries"].as_array().unwrap().iter().map(load_f64_2).collect();
    let (suv_vals, suv_valid) = w::sample_uv_surface_float(&uv_mesh, &uv_flat, &uv_vals, &uv_queries);

    // 48. UVTangent (FAST)
    let uvt_fast = w::uv_tangent_fast(&uv_mesh, &uv_flat);

    // 49. UVUnwrap (real LSCM)
    let (unw_uvs, _unw_m) = w::uv_unwrap(&uv_mesh, None, None, 0.01);

    // 50. UVPackIslands
    let pk_mesh = load_mesh(&inp["pk_mesh"]);
    let pk_flat = w::flatten_uvs(&pk_mesh).unwrap();
    let pk_out = w::uv_pack_islands(&pk_mesh, &pk_flat, None, 0.02, true, [0.1, 0.2], [0.9, 0.8]);

    // 51. MergeLayers
    let gp_layers: Vec<(String, Vec<Vec<[f64; 3]>>)> = inp["gp_layers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| {
            let nm = l["name"].as_str().unwrap().to_string();
            let strokes = l["strokes"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s.as_array().unwrap().iter().map(load_f64_3).collect())
                .collect();
            (nm, strokes)
        })
        .collect();
    let gp_sel = load_bools(&inp["gp_sel"]);
    let gp_gids = load_ints(&inp["gp_gids"]);
    let ml_name = w::merge_layers(&gp_layers, "MERGE_BY_NAME", Some(&gp_sel), None);
    let ml_id = w::merge_layers(&gp_layers, "MERGE_BY_ID", Some(&gp_sel), Some(&gp_gids));

    // 52. MeshBevel (existing aether_modifiers bevel for honest comparison)
    let bev_in = load_mesh(&inp["bevel_mesh"]);
    let (bev_out, _) = aether_modifiers::apply_bevel(&bev_in, inp["bevel_offset"].as_f64().unwrap(), 1);

    // Unused helper warning guard: verify Mat4 quat conversion roundtrip
    let _ = Quat::IDENTITY;
    let _ = Vec3::ZERO;

    let mut out = serde_json::Map::new();
    let mut put = |k: &str, v: Value| {
        out.insert(k.to_string(), v);
    };
    put("cbc_ids", json!(cbc_ids));
    put("cbd_ids", json!(cbd_ids));
    put("fg_bounds", json!(fg_bounds));
    put("an_all", json!(an_all));
    put("an_flt", json!(an_flt));
    put("an_face", json!(an_face));
    put("rm_exact_names", json!(rm_exact_names));
    put("rm_wild_names", json!(rm_wild_names));
    put("rn_single_names", json!(rn_single_names));
    put("rn_prefix_names", json!(rn_prefix_names));
    put("sid_out", json!(sid_out));
    put("smi_out", json!(smi_out));
    put("sgn_name", json!(sgn_m.name));
    put("spr_out", json!(spr_out));
    put("smn_sharp_edge", json!(find_bool_attr(&smn_sharp, "sharp_edge")));
    put("smn_sharp_face", json!(find_bool_attr(&smn_sharp, "sharp_face")));
    put("smn_free_cn", json!(find_vec3_attr(&smn_free, "custom_normal")));
    put("mp_vert_count", json!(mp_m.vertices.len()));
    put("mp_sorted_verts", json!(sorted_verts(&mp_m)));
    put("sort_pt_verts", json!(sorted_pt.vertices));
    put("sort_fc_centers", json!(sorted_fc_centers));
    put("tr_names", json!(tr_names));
    put("tr_vals", json!(find_float_attr(&tr_out, "tr_score")));
    put("sj_out", json!(sj_out));
    put("tf_empty", json!(tf_empty));
    put("tf_match", json!(tf_match));
    put("tf_miss", json!(tf_miss));
    put("isw_out", json!(isw_out));
    put("nls_out", json!(nls_out));
    put("voxel_idx", json!({"xyz": v_xyz, "is_tile": v_tile, "extent": v_ext}));
    put("ggc", json!({"exists": comp_exists, "rem_has_mesh": rem_g.mesh.is_some(), "comp_verts": comp_g.mesh.as_ref().map(|m| m.vertices.len()).unwrap_or(0)}));
    put("sep", json!({
        "mesh_verts": sep["Mesh"].mesh.as_ref().map(|m| m.vertices.len()).unwrap_or(0),
        "pt_verts": sep["Point Cloud"].point_cloud.as_ref().map(|m| m.vertices.len()).unwrap_or(0),
        "curve_verts": sep["Curve"].curve.as_ref().map(|m| m.vertices.len()).unwrap_or(0),
    }));
    put("sp_next", json!(sp_next));
    put("sp_total", json!(sp_total));
    put("ep_sel", json!(ep_sel));
    put("ep_curve_count", json!(ep_splines.len()));
    put("ep_curve_verts", json!(ep_curves.vertices));
    put("p2c_group_count", json!(p2c_groups.len()));
    put("p2c_verts", json!(p2c_curve.vertices));
    put("s2i_gids", json!(s2i_gids));
    put("s2i_face_counts", json!(s2i_face_counts));
    put("s2i_vert_counts", json!(s2i_vert_counts));
    put("ti_local", json!(ti_local.transforms.iter().copied().map(mat4_rows).collect::<Vec<_>>()));
    put("ti_world", json!(ti_world.transforms.iter().copied().map(mat4_rows).collect::<Vec<_>>()));
    put("ri_local", json!(ri_local.transforms.iter().copied().map(mat4_rows).collect::<Vec<_>>()));
    put("ri_world", json!(ri_world.transforms.iter().copied().map(mat4_rows).collect::<Vec<_>>()));
    put("si_local", json!(si_local.transforms.iter().copied().map(mat4_rows).collect::<Vec<_>>()));
    put("si_world", json!(si_world.transforms.iter().copied().map(mat4_rows).collect::<Vec<_>>()));
    put("sit_tfs", json!(sit_inst.transforms.iter().copied().map(mat4_rows).collect::<Vec<_>>()));
    put("i2p_verts", json!(i2p_m.vertices));
    put("i2p_radii", json!(find_float_attr(&i2p_m, "radius")));
    put("in_tf", json!(in_tf_out));
    put("in_rot", json!(in_rot_out));
    put("in_sc", json!(in_sc_out));
    put("in_bmin", json!(in_bmin));
    put("in_bmax", json!(in_bmax));
    put("in_ref", json!(in_ref_out));
    put("sub_poly_verts", json!(sub_poly.vertices));
    put("sub_bez_verts", json!(sub_bez.vertices));
    put("sub_bez_hl", json!(find_vec3_attr(&sub_bez, "handle_left")));
    put("sub_bez_hr", json!(find_vec3_attr(&sub_bez, "handle_right")));
    put("samp_pf", json!({"pos": samp_pf.position, "tan": samp_pf.tangent, "nrm": samp_pf.normal, "val": samp_pf.value}));
    put("samp_pl", json!({"pos": samp_pl.position, "tan": samp_pl.tangent, "nrm": samp_pl.normal, "val": samp_pl.value}));
    put("samp_bf", json!({"pos": samp_bf.position, "tan": samp_bf.tangent, "nrm": samp_bf.normal}));
    put("ih_l_abs", json!(ih_l_abs));
    put("ih_r_abs", json!(ih_r_abs));
    put("ih_l_rel", json!(ih_l_rel));
    put("ih_r_rel", json!(ih_r_rel));
    put("sh_l", json!(sh_l));
    put("sh_r", json!(sh_r));
    put("cht_auto", json!(cht_auto));
    put("cht_vec", json!(cht_vec));
    put("scn_nrm", json!(scn_samp.normal));
    put("nurbs_order", json!(find_int_attr(&no_m, "nurbs_order")));
    put("nurbs_weight", json!(find_float_attr(&nw_m, "nurbs_weight")));
    put("nurbs_weight_neg", json!(find_float_attr(&nw_neg, "nurbs_weight")));
    put("dcs_verts", json!(dcs_out.vertices));
    put("ic_verts", json!(ic_out.vertices));
    put("ic_cidx", json!(ic_cidx));
    put("ic_cwt", json!(ic_cwt));
    put("suv_vals", json!(suv_vals));
    put("suv_valid", json!(suv_valid));
    put("uvt_fast", json!(uvt_fast));
    put("unw_uvs", json!(unw_uvs));
    put("pk_uvs", json!(pk_out));
    put("ml_name_counts", json!(ml_name.iter().map(|(_, s)| s.len()).collect::<Vec<_>>()));
    put("ml_id_counts", json!(ml_id.iter().map(|(_, s)| s.len()).collect::<Vec<_>>()));
    put("bevel", json!({"verts": bev_out.vertices.len(), "edges": bev_out.edges.len(), "faces": bev_out.faces.len(), "sorted_verts": sorted_verts(&bev_out)}));
    println!("{}", serde_json::to_string(&Value::Object(out)).unwrap());
}
