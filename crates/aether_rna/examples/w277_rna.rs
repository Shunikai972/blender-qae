#![forbid(unsafe_code)]
//! Wave 277 differential harness for `aether_rna` vs Blender 5.2.2 LTS (`d13f752e3b9c`).

use aether_rna::runtime::{
    Binding, BindingMeta, CollectionBinding, RnaPointer, RnaRuntime, RnaValue,
};
use aether_rna::{get_property, validate_float_prop};
use std::collections::BTreeSet;

#[derive(Debug, Clone, PartialEq)]
struct RnaHost {
    location: [f64; 3],
    scale: [f64; 3],
    diffuse_color: [f64; 4],
    matrix_world: [f64; 16],
    bevel_width: f64,
    bevel_segments: i64,
    bevel_offset_type: String,
    snap_elements: BTreeSet<String>,
    parent: Option<RnaPointer>,
    collection_objects: Vec<RnaPointer>,
}

fn main() {
    let mut rt = RnaRuntime::<RnaHost>::default();

    // Dynamic array shapes: Object.location [3], Object.scale [3], Material.diffuse_color [4], Object.matrix_world [4,4] readonly
    rt.register_with_meta(
        "Object",
        "location",
        Binding {
            array_len: Some(3),
            get: Box::new(|h| Ok(RnaValue::FloatArray(h.location.to_vec()))),
            set: Some(Box::new(|h, v| {
                let RnaValue::FloatArray(a) = v else { return Err("type".into()); };
                h.location = [a[0], a[1], a[2]];
                Ok(())
            })),
            update: None,
        },
        BindingMeta { array_shape: Some(vec![3]), ..Default::default() },
    )
    .unwrap();

    rt.register_with_meta(
        "Object",
        "scale",
        Binding {
            array_len: Some(3),
            get: Box::new(|h| Ok(RnaValue::FloatArray(h.scale.to_vec()))),
            set: Some(Box::new(|h, v| {
                let RnaValue::FloatArray(a) = v else { return Err("type".into()); };
                h.scale = [a[0], a[1], a[2]];
                Ok(())
            })),
            update: None,
        },
        BindingMeta { array_shape: Some(vec![3]), ..Default::default() },
    )
    .unwrap();

    rt.register_with_meta(
        "Material",
        "diffuse_color",
        Binding {
            array_len: Some(4),
            get: Box::new(|h| Ok(RnaValue::FloatArray(h.diffuse_color.to_vec()))),
            set: Some(Box::new(|h, v| {
                let RnaValue::FloatArray(a) = v else { return Err("type".into()); };
                h.diffuse_color = [a[0], a[1], a[2], a[3]];
                Ok(())
            })),
            update: None,
        },
        BindingMeta { array_shape: Some(vec![4]), ..Default::default() },
    )
    .unwrap();

    rt.register_with_meta(
        "Object",
        "matrix_world",
        Binding {
            array_len: Some(16),
            get: Box::new(|h| Ok(RnaValue::FloatArray(h.matrix_world.to_vec()))),
            set: None,
            update: None,
        },
        BindingMeta { array_shape: Some(vec![4, 4]), ..Default::default() },
    )
    .unwrap();

    rt.register(
        "BevelModifier",
        "width",
        Binding {
            array_len: None,
            get: Box::new(|h| Ok(RnaValue::Float(h.bevel_width))),
            set: Some(Box::new(|h, v| {
                let RnaValue::Float(x) = v else { return Err("type".into()); };
                h.bevel_width = x;
                Ok(())
            })),
            update: None,
        },
    )
    .unwrap();

    rt.register(
        "BevelModifier",
        "segments",
        Binding {
            array_len: None,
            get: Box::new(|h| Ok(RnaValue::Int(h.bevel_segments))),
            set: Some(Box::new(|h, v| {
                let RnaValue::Int(x) = v else { return Err("type".into()); };
                h.bevel_segments = x;
                Ok(())
            })),
            update: None,
        },
    )
    .unwrap();

    rt.register_with_meta(
        "BevelModifier",
        "offset_type",
        Binding {
            array_len: None,
            get: Box::new(|h| Ok(RnaValue::String(h.bevel_offset_type.clone()))),
            set: Some(Box::new(|h, v| {
                let RnaValue::String(s) = v else { return Err("type".into()); };
                h.bevel_offset_type = s;
                Ok(())
            })),
            update: None,
        },
        BindingMeta { is_enum_flag: false, ..Default::default() },
    )
    .unwrap();

    rt.register_with_meta(
        "ToolSettings",
        "snap_elements",
        Binding {
            array_len: None,
            get: Box::new(|h| Ok(RnaValue::EnumFlags(h.snap_elements.clone()))),
            set: Some(Box::new(|h, v| {
                let RnaValue::EnumFlags(f) = v else { return Err("type".into()); };
                h.snap_elements = f;
                Ok(())
            })),
            update: None,
        },
        BindingMeta { is_enum_flag: true, ..Default::default() },
    )
    .unwrap();

    rt.register_with_meta(
        "Object",
        "parent",
        Binding {
            array_len: None,
            get: Box::new(|h| Ok(h.parent.clone().map_or(RnaValue::Null, RnaValue::Pointer))),
            set: Some(Box::new(|h, v| match v {
                RnaValue::Null => { h.parent = None; Ok(()) }
                RnaValue::Pointer(p) => { h.parent = Some(p); Ok(()) }
                _ => Err("type".into()),
            })),
            update: None,
        },
        BindingMeta { pointer_target: Some("Object".into()), ..Default::default() },
    )
    .unwrap();

    rt.register_collection_with_target(
        "Collection",
        "objects",
        CollectionBinding {
            list: Box::new(|h| Ok(h.collection_objects.clone())),
            add: Some(Box::new(|h, p| { h.collection_objects.push(p); Ok(()) })),
            remove: Some(Box::new(|h, i| {
                if i >= h.collection_objects.len() { return Err("oob".into()); }
                h.collection_objects.remove(i);
                Ok(())
            })),
            update: None,
        },
        "Object",
    )
    .unwrap();

    let mut host = RnaHost {
        location: [0.0; 3],
        scale: [1.0; 3],
        diffuse_color: [0.8, 0.8, 0.8, 1.0],
        matrix_world: [
            1.0, 0.0, 0.0, 0.0,
            0.0, 1.0, 0.0, 0.0,
            0.0, 0.0, 1.0, 0.0,
            0.0, 0.0, 0.0, 1.0,
        ],
        bevel_width: 0.1,
        bevel_segments: 1,
        bevel_offset_type: "OFFSET".into(),
        snap_elements: BTreeSet::new(),
        parent: None,
        collection_objects: Vec::new(),
    };

    // Valid array writes (checks f32 rounding and clamping matching Blender)
    rt.write_batch(
        &mut host,
        &[
            ("Object", "location", RnaValue::FloatArray(vec![1.3, -2.7, 0.15])),
            ("Object", "scale", RnaValue::FloatArray(vec![2.0, 0.5, 1.25])),
            ("Material", "diffuse_color", RnaValue::FloatArray(vec![-0.2, 0.3, 1.5, 0.7])),
            ("BevelModifier", "width", RnaValue::Float(0.27)),
            ("BevelModifier", "segments", RnaValue::Int(2000)),
            ("BevelModifier", "offset_type", RnaValue::String("WIDTH".into())),
            ("ToolSettings", "snap_elements", RnaValue::EnumFlags(BTreeSet::from(["VERTEX".into(), "EDGE".into()]))),
            ("Object", "parent", RnaValue::Pointer(RnaPointer { id: Some(1), struct_id: "Object".into(), name: "Parent".into() })),
        ],
    )
    .unwrap();
    rt.collection_add(
        &mut host,
        "Collection",
        "objects",
        RnaPointer { id: Some(2), struct_id: "Object".into(), name: "Child".into() },
    )
    .unwrap();

    // Negative / invalid rejections (must leave host untouched)
    let snap = host.clone();
    let reject_short_arr = rt.write_batch(&mut host, &[("Object", "location", RnaValue::FloatArray(vec![1.0, 2.0]))]).is_err();
    let reject_long_arr = rt.write_batch(&mut host, &[("Object", "location", RnaValue::FloatArray(vec![1.0, 2.0, 3.0, 4.0]))]).is_err();
    let reject_nan = rt.write_batch(&mut host, &[("BevelModifier", "width", RnaValue::Float(f64::NAN))]).is_err();
    let reject_inf = rt.write_batch(&mut host, &[("Object", "location", RnaValue::FloatArray(vec![0.0, f64::INFINITY, 0.0]))]).is_err();
    let reject_neg_inf = rt.write_batch(&mut host, &[("BevelModifier", "width", RnaValue::Float(f64::NEG_INFINITY))]).is_err();
    let reject_frac_int = validate_float_prop("BevelModifier", "segments", 2.5).is_err();
    let reject_readonly = rt.write_batch(&mut host, &[("Object", "matrix_world", RnaValue::FloatArray(vec![0.0; 16]))]).is_err();
    let reject_scalar_enum_flag = rt.write_batch(&mut host, &[("BevelModifier", "offset_type", RnaValue::EnumFlags(BTreeSet::from(["OFFSET".into()])))]).is_err();
    let reject_flag_enum_scalar = rt.write_batch(&mut host, &[("ToolSettings", "snap_elements", RnaValue::String("VERTEX".into()))]).is_err();
    let reject_bad_flag = rt.write_batch(&mut host, &[("ToolSettings", "snap_elements", RnaValue::EnumFlags(BTreeSet::from(["VERTEX".into(), "__BAD__".into()])))]).is_err();
    let reject_bad_ptr_subtype = rt.write_batch(&mut host, &[("Object", "parent", RnaValue::Pointer(RnaPointer { id: Some(3), struct_id: "Mesh".into(), name: "Cube".into() }))]).is_err();
    let reject_bad_col_subtype = rt.collection_add(&mut host, "Collection", "objects", RnaPointer { id: Some(4), struct_id: "Material".into(), name: "Mat".into() }).is_err();
    let unchanged_after_rejects = host == snap;

    let mat_ro = get_property("Object", "matrix_world").map(|p| p.readonly).unwrap_or(false);
    let mut flags_sorted: Vec<&str> = host.snap_elements.iter().map(|s| s.as_str()).collect();
    flags_sorted.sort();
    let flags_json = flags_sorted.iter().map(|s| format!("\"{s}\"")).collect::<Vec<_>>().join(",");
    let shape_mw = rt.binding_meta("Object", "matrix_world").and_then(|m| m.array_shape.clone()).unwrap_or_default();

    println!(
        "{{\"location\":[{:.12},{:.12},{:.12}],\"scale\":[{:.12},{:.12},{:.12}],\"diffuse_color\":[{:.12},{:.12},{:.12},{:.12}],\"bevel_width\":{:.12},\"bevel_segments\":{},\"bevel_offset_type\":\"{}\",\"snap_elements\":[{}],\"matrix_world_readonly\":{},\"matrix_world_shape\":[{}],\"collection_count\":{},\"parent_name\":\"{}\",\"reject_short_arr\":{},\"reject_long_arr\":{},\"reject_nan\":{},\"reject_inf\":{},\"reject_neg_inf\":{},\"reject_frac_int\":{},\"reject_readonly\":{},\"reject_scalar_enum_flag\":{},\"reject_flag_enum_scalar\":{},\"reject_bad_flag\":{},\"reject_bad_ptr_subtype\":{},\"reject_bad_col_subtype\":{},\"unchanged_after_rejects\":{}}}",
        host.location[0], host.location[1], host.location[2],
        host.scale[0], host.scale[1], host.scale[2],
        host.diffuse_color[0], host.diffuse_color[1], host.diffuse_color[2], host.diffuse_color[3],
        host.bevel_width,
        host.bevel_segments,
        host.bevel_offset_type,
        flags_json,
        mat_ro,
        shape_mw.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(","),
        host.collection_objects.len(),
        host.parent.as_ref().map(|p| p.name.as_str()).unwrap_or(""),
        reject_short_arr, reject_long_arr, reject_nan, reject_inf, reject_neg_inf,
        reject_frac_int, reject_readonly, reject_scalar_enum_flag, reject_flag_enum_scalar,
        reject_bad_flag, reject_bad_ptr_subtype, reject_bad_col_subtype, unchanged_after_rejects,
    );
}
