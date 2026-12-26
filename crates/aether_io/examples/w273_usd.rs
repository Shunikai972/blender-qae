#![forbid(unsafe_code)]
//! W273 differential runner for `usd.comp.variant`, `usd.skel.remap`, and `usd.skel.inbetween`.
use aether_io::usdc_anim::skel::{
    apply_blend_shape_inbetween, import_skel_bindings_and_shapes, remap_and_skin,
};
use aether_io::usdc_composition::scalar::{resolve_livrps_defaults, ScalarValue};
use serde_json::{json, Map, Value};
use std::fs;
use std::path::{Component, Path};

fn encode(v: &ScalarValue) -> Value {
    match v {
        ScalarValue::Bool(x) => json!(x),
        ScalarValue::Int(x) => json!(x),
        ScalarValue::UInt(x) => json!(x),
        ScalarValue::Real(x) if x.is_finite() => json!(x),
        ScalarValue::Real(x) => json!({ "nonfinite": x.to_string() }),
        ScalarValue::Text(x) => json!(x),
        ScalarValue::Vector(x) if x.iter().all(|v| v.is_finite()) => json!(x),
        ScalarValue::Vector(_) => json!({ "unsupported_vec": true }),
        ScalarValue::Blocked => Value::Null,
        ScalarValue::Unsupported(k) => json!({ "unsupported": k }),
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args[0].as_str() {
        "livrps" => {
            let p = Path::new(&args[1]);
            let dir = p.parent().unwrap();
            let load_payloads = args.get(2).map(|s| s == "1").unwrap_or(true);
            let resolver = |name: &str| {
                let a = Path::new(name);
                if a.components().count() != 1 || !matches!(a.components().next(), Some(Component::Normal(_))) {
                    return None;
                }
                fs::read(dir.join(a)).ok()
            };
            let res = resolve_livrps_defaults(&fs::read(p).unwrap(), &resolver, 8, load_payloads).unwrap();
            let mut map = Map::new();
            for (k, v) in res.defaults {
                map.insert(k, encode(&v.value));
            }
            println!("{}", json!({
                "defaults": map,
                "unresolved_assets": res.unresolved_assets,
                "unsupported_arcs": res.unsupported_arcs,
            }));
        }
        "skel" => {
            let bytes = fs::read(&args[1]).unwrap();
            let spec: Value = serde_json::from_str(&fs::read_to_string(&args[2]).unwrap()).unwrap();
            let data = import_skel_bindings_and_shapes(&bytes).unwrap();
            let rest_verts: Vec<[f64; 3]> = serde_json::from_value(spec["rest_verts"].clone()).unwrap();
            let anim_joints: Vec<String> = serde_json::from_value(spec["anim_joints"].clone()).unwrap();
            let anim_world: Vec<[[f64; 4]; 4]> = serde_json::from_value(spec["anim_world"].clone()).unwrap();
            let binding = &data.bindings[0];
            let skel_path = binding.skeleton_path.as_ref().unwrap();
            let (skin_mats, skinned) = remap_and_skin(
                &rest_verts,
                &data.skel_joints[skel_path],
                &data.skel_bind_transforms[skel_path],
                &anim_joints,
                &anim_world,
                binding,
            ).unwrap();
            let mut bs_eval = Vec::new();
            if let Some(bs_path) = binding.blend_shape_targets.first() {
                if let Some(shape) = data.blend_shapes.get(bs_path) {
                    let weights: Vec<f64> = serde_json::from_value(spec["blend_weights"].clone()).unwrap();
                    for w in weights {
                        let mut v = rest_verts.clone();
                        apply_blend_shape_inbetween(&mut v, shape, w).unwrap();
                        bs_eval.push(json!({ "weight": w, "verts": v }));
                    }
                }
            }
            println!("{}", json!({
                "geom_bind_transform": binding.geom_bind_transform,
                "skel_joints": binding.skel_joints,
                "element_size": binding.element_size,
                "skin_mats": skin_mats,
                "skinned_verts": skinned,
                "blend_shape_samples": bs_eval,
                "blend_shape_count": data.blend_shapes.len(),
            }));
        }
        other => panic!("unknown mode {other}"),
    }
}
