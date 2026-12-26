use aether_geometry::{Bvh, Face, Mesh};
use serde::Deserialize;
use std::{env, fs, error::Error};

#[derive(Deserialize)]
struct Case {
    name: String,
    vertices: Vec<[f64; 3]>,
    faces: Vec<Face>,
}

#[derive(Deserialize)]
struct Input {
    before: Vec<Case>,
    after: Vec<Case>,
}

fn check(label: &str, a: &Case, b: &Case, expect_hit: bool) {
    let mesh_a = Mesh::new(&a.name, a.vertices.clone(), a.faces.clone());
    let mesh_b = Mesh::new(&b.name, b.vertices.clone(), b.faces.clone());
    let bvh_a = Bvh::from_mesh(&mesh_a);
    let bvh_b = Bvh::from_mesh(&mesh_b);
    let report = bvh_a.intersections_with(&bvh_b, 0.0, 32);
    let clearance = bvh_a.clearance_to(&bvh_b);
    println!("{}",serde_json::json!({"stage":label,"backend":"blender_official+rust_native_query","object_a":a.name,"object_b":b.name,"intersection":report,"clearance":clearance}));
    if expect_hit {
        assert!(report.intersecting, "before case must intersect");
        assert!(!report.affected_faces_a.is_empty());
        assert!(!report.affected_faces_b.is_empty());
    } else {
        assert!(!report.intersecting, "after case must not intersect");
        let c = clearance.as_ref().expect("after clearance is missing");
        assert!((c.minimum_distance_m - 0.25).abs() <= 1e-6,
            "clearance was {}, expected 0.25", c.minimum_distance_m);
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let path = env::args().nth(1).ok_or("usage: hybrid_collision_proof <input.json>")?;
    let input: Input = serde_json::from_str(&fs::read_to_string(path)?)?;
    assert_eq!(input.before.len(), 2, "before must contain two objects");
    assert_eq!(input.after.len(), 2, "after must contain two objects");
    check("before", &input.before[0], &input.before[1], true);
    check("after", &input.after[0], &input.after[1], false);

    Ok(())
}