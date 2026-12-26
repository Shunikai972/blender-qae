use aether_physics::rigid3d::*;

fn body(shape: RigidShape3D, mass: f64, position: [f64; 3]) -> RigidBody3D {
    RigidBody3D {
        shape,
        mass,
        position,
        orientation: [0., 0., 0., 1.],
        velocity: [0.; 3],
        angular_velocity: [0.; 3],
        restitution: 0.,
        friction: 0.6,
        linear_damping: 0.05,
        angular_damping: 0.1,
    }
}

fn world(bodies: Vec<RigidBody3D>) -> RigidWorld3D {
    RigidWorld3D {
        bodies,
        joints: vec![],
        gravity: [0.; 3],
        ground_z: None,
        frame: 0,
    }
}

fn settings() -> RigidSettings3D {
    RigidSettings3D {
        dt: 1. / 120.,
        minimum_substeps: 4,
        max_substeps: 128,
        iterations: 16,
    }
}

fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn scale(a: [f64; 3], s: f64) -> [f64; 3] {
    [a[0] * s, a[1] * s, a[2] * s]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(a: [f64; 3]) -> f64 {
    dot(a, a).sqrt()
}

fn rotate(q: [f64; 4], v: [f64; 3]) -> [f64; 3] {
    let u = [q[0], q[1], q[2]];
    let uv = cross(u, v);
    let uuv = cross(u, uv);
    add(v, add(scale(uv, 2. * q[3]), scale(uuv, 2.)))
}

fn sphere_radius(body: &RigidBody3D) -> f64 {
    match body.shape {
        RigidShape3D::Sphere { radius } => radius,
        _ => panic!("expected a sphere"),
    }
}

fn box_half(body: &RigidBody3D) -> [f64; 3] {
    match body.shape {
        RigidShape3D::Box { half } => half,
        _ => panic!("expected a box"),
    }
}

fn sphere_sphere_clearance(a: &RigidBody3D, b: &RigidBody3D) -> f64 {
    length(sub(a.position, b.position)) - sphere_radius(a) - sphere_radius(b)
}

// Positive means separated; negative means the sphere intersects the OBB.
fn sphere_box_clearance(sphere: &RigidBody3D, obb: &RigidBody3D) -> f64 {
    let radius = sphere_radius(sphere);
    let half = box_half(obb);
    let q = obb.orientation;
    let local = rotate(
        [-q[0], -q[1], -q[2], q[3]],
        sub(sphere.position, obb.position),
    );
    let closest = [
        local[0].clamp(-half[0], half[0]),
        local[1].clamp(-half[1], half[1]),
        local[2].clamp(-half[2], half[2]),
    ];
    let distance = length(sub(local, closest));
    if distance > 1e-12 {
        distance - radius
    } else {
        let face_distance = (0..3)
            .map(|i| half[i] - local[i].abs())
            .fold(f64::INFINITY, f64::min);
        -face_distance - radius
    }
}

fn assert_finite(w: &RigidWorld3D) {
    for b in &w.bodies {
        assert!(b.position.iter().all(|x| x.is_finite()));
        assert!(b.velocity.iter().all(|x| x.is_finite()));
        assert!(b.angular_velocity.iter().all(|x| x.is_finite()));
        let norm = b.orientation.iter().map(|x| x * x).sum::<f64>();
        assert!(norm.is_finite() && (norm - 1.).abs() < 1e-8);
    }
}

// These are invariants of the implemented discrete solver, not a Bullet or
// Blender differential comparison.
#[test]
fn asymmetric_glancing_spheres_are_repeatable_and_bounded() {
    let mut a = body(RigidShape3D::Sphere { radius: 0.25 }, 1., [-0.9, 0., 0.]);
    a.velocity = [2., 0.3, 0.];
    let b = body(RigidShape3D::Sphere { radius: 0.35 }, 3., [0.9, 0.12, 0.]);
    let mut wa = world(vec![a, b]);
    let mut wb = wa.clone();
    let initial_ke = wa
        .bodies
        .iter()
        .map(|b| 0.5 * b.mass * dot(b.velocity, b.velocity))
        .sum::<f64>();
    let mut contacts = 0;
    let mut final_kinetic = 0.;

    for _ in 0..120 {
        let ra = wa.step(settings(), &[]).unwrap();
        let rb = wb.step(settings(), &[]).unwrap();
        assert_eq!(format!("{ra:?}"), format!("{rb:?}"));
        contacts += ra.contacts;
        final_kinetic = ra.kinetic_j;
    }

    assert!(contacts > 0);
    assert_eq!(format!("{wa:?}"), format!("{wb:?}"));
    assert_finite(&wa);
    assert!(final_kinetic.is_finite());
    assert!(
        final_kinetic <= initial_ke + 0.75,
        "initial={initial_ke}, final={final_kinetic}"
    );
    let clearance = sphere_sphere_clearance(&wa.bodies[0], &wa.bodies[1]);
    assert!(clearance >= -0.03, "sphere clearance={clearance}");
}

#[test]
fn fixed_rotated_box_glancing_contact_preserves_separation() {
    let mut fixed = body(
        RigidShape3D::Box {
            half: [0.4, 0.3, 0.3],
        },
        0.,
        [0.; 3],
    );
    fixed.orientation = [0., 0., (0.4_f64).sin(), (0.4_f64).cos()];
    let mut moving = body(RigidShape3D::Sphere { radius: 0.16 }, 2., [-1.2, 0., 0.]);
    moving.velocity = [2.4, 0.35, 0.];
    let mut w = world(vec![fixed, moving]);
    let mut saw_contact = false;

    for _ in 0..120 {
        let report = w.step(settings(), &[]).unwrap();
        saw_contact |= report.contacts > 0;
        assert!(report.kinetic_j.is_finite());
        assert_finite(&w);
    }

    assert!(saw_contact);
    assert_eq!(w.bodies[0].position, [0.; 3]);
    assert_eq!(w.bodies[0].velocity, [0.; 3]);
    let clearance = sphere_box_clearance(&w.bodies[1], &w.bodies[0]);
    assert!(clearance >= -0.02, "sphere/OBB clearance={clearance}");
}

#[test]
fn invalid_input_errors_are_atomic() {
    let mut w = world(vec![body(
        RigidShape3D::Sphere { radius: 0.2 },
        1.,
        [0.; 3],
    )]);
    let before = format!("{w:?}");
    assert!(w
        .step(
            RigidSettings3D {
                dt: 0.,
                ..Default::default()
            },
            &[],
        )
        .is_err());
    assert_eq!(format!("{w:?}"), before);

    let mut invalid = w.clone();
    invalid.bodies[0].mass = f64::NAN;
    let before = format!("{invalid:?}");
    assert!(invalid.step(settings(), &[]).is_err());
    assert_eq!(format!("{invalid:?}"), before);
}
