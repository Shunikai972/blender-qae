//! Wave 111 multi-frame physics example: Rigid Body CCD bounce + Cloth drape with bending constraints.
use aether_geometry::{Face, Mesh};
use aether_physics::{add_cloth_bending_constraints, step_rigid_world_ccd, ClothSimulation, RigidBody, RigidBodyWorld};
use serde_json::json;

fn main() {
    // 1. Rigid body sphere free-fall + bounce (60 fps, 10 substeps/frame, z0=3.0, r=0.5, g=-9.81, e=0.6)
    let mut world = RigidBodyWorld {
        bodies: vec![RigidBody {
            name: "Ball".into(),
            position: [0.0, 0.0, 3.0],
            velocity: [0.0, 0.0, 0.0],
            mass: 1.0,
            radius: 0.5,
            restitution: 0.6,
            friction: 0.0,
        }],
        gravity: [0.0, 0.0, -9.81],
        ground_z: 0.0,
        frame: 0,
    };
    let substeps = 10usize;
    let dt = (1.0 / 60.0) / substeps as f64;
    let mut rigid_z = Vec::with_capacity(91);
    let mut rigid_e = Vec::with_capacity(91);
    let mut total_contacts = 0usize;
    let mut ccd_clamps = 0usize;
    rigid_z.push(world.bodies[0].position[2]);
    for _f in 1..=90 {
        let mut last_e = 0.0;
        for _ in 0..substeps {
            let rep = step_rigid_world_ccd(&mut world, dt, &[]);
            total_contacts += rep.contacts.len();
            ccd_clamps += rep.ccd_clamps;
            last_e = rep.total_energy_j;
        }
        rigid_z.push(world.bodies[0].position[2]);
        rigid_e.push(last_e);
    }

    // 2. Hanging cloth sheet (6x6 grid in XZ plane at z=2..3, x=-0.5..0.5, top corners pinned)
    let n = 6usize;
    let mut verts = Vec::new();
    let mut faces = Vec::new();
    for iy in 0..n {
        for ix in 0..n {
            let x = -0.5 + (ix as f64) / ((n - 1) as f64);
            let z = 2.0 + (iy as f64) / ((n - 1) as f64);
            verts.push([x, 0.0, z]);
        }
    }
    for iy in 0..(n - 1) {
        for ix in 0..(n - 1) {
            let a = (iy * n + ix) as u32;
            let b = a + 1;
            let c = a + n as u32 + 1;
            let d = a + n as u32;
            faces.push(Face { vertices: vec![a, b, c, d], material_index: 0, smooth: true });
        }
    }
    let mesh = Mesh::new("Cloth", verts, faces);
    let top_l = (n - 1) * n;
    let top_r = (n - 1) * n + (n - 1);
    let mut cloth = ClothSimulation::from_mesh(mesh, [top_l, top_r], 0.0005);
    cloth.damping = 0.992;
    cloth.ground_z = Some(0.0);
    cloth.solver_iterations = 12;
    let bend_added = add_cloth_bending_constraints(&mut cloth, 0.02);
    let mut cloth_min_z = Vec::new();
    let mut cloth_max_edge_err = 0.0_f64;
    let mut nan_count = 0usize;
    let p_l0 = cloth.mesh.vertices[top_l];
    let p_r0 = cloth.mesh.vertices[top_r];
    let dt_c = (1.0 / 24.0) / 4.0;
    for _f in 1..=24 {
        for _ in 0..4 {
            cloth.step(dt_c, &[], None);
        }
        let diag = cloth.validate();
        nan_count += diag.nan_or_inf_values;
        cloth_max_edge_err = cloth_max_edge_err.max(diag.max_constraint_error_m);
        let mz = cloth.mesh.vertices.iter().map(|v| v[2]).fold(f64::INFINITY, f64::min);
        cloth_min_z.push(mz);
    }
    let pin_drift = (0..3)
        .map(|k| (cloth.mesh.vertices[top_l][k] - p_l0[k]).abs().max((cloth.mesh.vertices[top_r][k] - p_r0[k]).abs()))
        .fold(0.0_f64, f64::max);

    println!(
        "{}",
        serde_json::to_string(&json!({
            "rigid_z": rigid_z,
            "rigid_e": rigid_e,
            "total_contacts": total_contacts,
            "ccd_clamps": ccd_clamps,
            "bend_constraints": bend_added,
            "cloth_min_z": cloth_min_z,
            "cloth_max_edge_err": cloth_max_edge_err,
            "cloth_nan_count": nan_count,
            "cloth_pin_drift": pin_drift,
        }))
        .unwrap()
    );
}
