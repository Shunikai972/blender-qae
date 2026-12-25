use aether_geometry::isurface::surface_nets;
use aether_physics::{step_rigid_world_ccd, RigidBody, RigidBodyWorld};

fn main() {
    // 1. Ambiguous saddle cell: two diagonally touching interior voxels at (1,1,1) and (2,2,1).
    let dims = [4usize, 4, 4];
    let mut vals = vec![0.0f64; 64];
    vals[1 + 4 * (1 + 4 * 1)] = 1.0;
    vals[2 + 4 * (2 + 4 * 1)] = 1.0;
    let sn = surface_nets(&vals, dims, 1.0, [-1.5, -1.5, -1.5], 0.5, false).unwrap();
    let sn_vol = sn.signed_volume();
    let (mut min_z, mut max_z) = (f64::INFINITY, f64::NEG_INFINITY);
    for v in &sn.vertices { min_z = min_z.min(v[2]); max_z = max_z.max(v[2]); }
    let sn_non_manifold = {
        let e2f = aether_geometry::build_edge_to_faces(&sn);
        e2f.values().filter(|fs| fs.len() > 2).count()
    };

    // 2. Two-sphere 1D collision in zero gravity (mA=1, vA=+3, mB=2, vB=-1, e=1.0).
    let mut w_col = RigidBodyWorld {
        bodies: vec![
            RigidBody { name: "A".into(), position: [-1.5, 0.0, 2.0], velocity: [3.0, 0.0, 0.0], radius: 0.5, mass: 1.0, restitution: 1.0, friction: 0.0 },
            RigidBody { name: "B".into(), position: [1.5, 0.0, 2.0], velocity: [-1.0, 0.0, 0.0], radius: 0.5, mass: 2.0, restitution: 1.0, friction: 0.0 },
        ],
        gravity: [0.0, 0.0, 0.0],
        ground_z: -10.0,
        frame: 0,
    };
    let p_init = 1.0 * 3.0 + 2.0 * (-1.0);
    let dt = 1.0 / 240.0;
    for _ in 0..240 {
        step_rigid_world_ccd(&mut w_col, dt, &[]);
    }
    let va_end = w_col.bodies[0].velocity[0];
    let vb_end = w_col.bodies[1].velocity[0];
    let p_end = 1.0 * va_end + 2.0 * vb_end;

    // 3. Coulomb sliding friction on flat ground (v0=4.0, mu=0.5, e=0.0, g=9.81, t=0.5s).
    let mut w_fric = RigidBodyWorld {
        bodies: vec![
            RigidBody { name: "S".into(), position: [0.0, 0.0, 0.5], velocity: [4.0, 0.0, 0.0], radius: 0.5, mass: 1.0, restitution: 0.0, friction: 0.5 },
        ],
        gravity: [0.0, 0.0, -9.81],
        ground_z: 0.0,
        frame: 0,
    };
    for _ in 0..120 {
        step_rigid_world_ccd(&mut w_fric, dt, &[]);
    }
    let fric_vx = w_fric.bodies[0].velocity[0];
    let fric_x = w_fric.bodies[0].position[0];

    println!(
        "{{\"sn_verts\":{},\"sn_faces\":{},\"sn_vol\":{:.6},\"sn_non_manifold\":{},\"sn_z\":[{:.4},{:.4}],\"col_va\":{:.6},\"col_vb\":{:.6},\"col_p_err\":{:.8},\"fric_vx\":{:.6},\"fric_x\":{:.6}}}",
        sn.vertices.len(), sn.faces.len(), sn_vol, sn_non_manifold, min_z, max_z,
        va_end, vb_end, (p_end - p_init).abs(), fric_vx, fric_x
    );
}
