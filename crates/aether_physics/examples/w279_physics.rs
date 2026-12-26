#![forbid(unsafe_code)]
//! Differential cloth pressure & sewing harness (Wave 279) vs Blender 5.2.2 LTS (`d13f752e3b9c`).

use aether_geometry::{Face, Mesh};
use aether_math::Vec3;
use aether_physics::cloth_pressure::{
    apply_cloth_sewing_constraints, compute_cloth_pressure_forces,
    compute_cloth_pressure_forces_with_volume, compute_cloth_sewing_forces, SewingEdge,
};
use std::fmt::Write;

fn fmt_vecs(vs: &[[f64; 3]]) -> String {
    let mut s = String::from("[");
    for (i, v) in vs.iter().enumerate() {
        if i > 0 { s.push(','); }
        let _ = write!(s, "[{:.12},{:.12},{:.12}]", v[0], v[1], v[2]);
    }
    s.push(']');
    s
}

fn simulate_pressure_cube(uniform_p: f64, pfactor: f64, frames: usize) -> Vec<(usize, f64)> {
    let mut cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
    let init_vol = cube.signed_volume();
    let n = cube.vertices.len();
    let rest_edges: Vec<(usize, usize, f64)> = cube
        .edges
        .iter()
        .map(|&[a, b]| {
            let d = Vec3::from_array(cube.vertices[a as usize])
                .distance(Vec3::from_array(cube.vertices[b as usize]));
            (a as usize, b as usize, d)
        })
        .collect();
    let mut vel = vec![Vec3::ZERO; n];
    let dt = 1.0 / 24.0;
    let substeps = 5;
    let h = dt / substeps as f64;
    // Blender sets per-vertex mass directly (`SIM_mass_spring.cc:194`), not mass / n.
    let mass = 1.0;
    let k = 15.0 / 2.0; // tension_stiffness / avg_edge_len
    let mut out = vec![(1, init_vol)];
    for frame in 2..=frames {
        for _ in 0..substeps {
            let (pf, _) = compute_cloth_pressure_forces_with_volume(
                &cube, uniform_p, pfactor, init_vol, false, 0.0,
            ).unwrap();
            let mut forces: Vec<Vec3> = pf.into_iter().map(Vec3::from_array).collect();
            for &(a, b, rest) in &rest_edges {
                let pa = Vec3::from_array(cube.vertices[a]);
                let pb = Vec3::from_array(cube.vertices[b]);
                let d = pb - pa;
                let len = d.length();
                if len > 1e-12 {
                    let dir = d / len;
                    let f = dir * (k * (len - rest));
                    forces[a] = forces[a] + f;
                    forces[b] = forces[b] - f;
                }
            }
            for i in 0..n {
                vel[i] = (vel[i] + forces[i] * (h / mass)) * 0.92;
                let p = Vec3::from_array(cube.vertices[i]) + vel[i] * h;
                cube.vertices[i] = p.to_array();
            }
        }
        out.push((frame, cube.signed_volume()));
    }
    out
}

fn main() {
    let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
    let f_p3 = compute_cloth_pressure_forces(&cube, 3.0, 1.0).unwrap();
    let f_n3 = compute_cloth_pressure_forces(&cube, -3.0, 1.0).unwrap();
    let f_z = compute_cloth_pressure_forces(&cube, 0.0, 1.0).unwrap();
    let f_f2 = compute_cloth_pressure_forces(&cube, 3.0, 2.0).unwrap();

    // Expanded cube (vol = 27.0 > init_vol = 8.0) -> Boyle restoring term reduces effective pressure
    let big_cube = Mesh::create_box("BigCube", [3.0, 3.0, 3.0]);
    let (_, p_eff_big) = compute_cloth_pressure_forces_with_volume(&big_cube, 3.0, 1.0, 8.0, false, 0.0).unwrap();
    // Compressed cube (vol = 1.0 < init_vol = 8.0) -> Boyle term increases effective pressure (clamped at |3| + 200)
    let small_cube = Mesh::create_box("SmallCube", [1.0, 1.0, 1.0]);
    let (_, p_eff_small) = compute_cloth_pressure_forces_with_volume(&small_cube, 3.0, 1.0, 8.0, false, 0.0).unwrap();
    // Open quad -> initial volume <= 1e-6 so no Boyle term, pure uniform * factor
    let quad = Mesh::new(
        "Q",
        vec![[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.0, 1.0, 0.0], [0.0, 1.0, 0.0]],
        vec![Face { vertices: vec![0, 1, 2, 3], material_index: 0, smooth: false }],
    );
    let (f_quad, p_eff_quad) = compute_cloth_pressure_forces_with_volume(&quad, 3.0, 2.0, 0.0, false, 0.0).unwrap();

    // Sewing forces matching SIM_mass_spring.cc:394-412
    let sew_pos = [[-0.5, 0.0, 0.0], [0.5, 0.0, 0.0]];
    let sew_edges = [SewingEdge { a: 0, b: 1 }];
    let sf_2 = compute_cloth_sewing_forces(&sew_pos, &sew_edges, 15.0, 0.75, 2.0).unwrap();
    let sf_20 = compute_cloth_sewing_forces(&sew_pos, &sew_edges, 15.0, 0.75, 20.0).unwrap();
    let sf_0 = compute_cloth_sewing_forces(&sew_pos, &sew_edges, 15.0, 0.75, 0.0).unwrap();

    // PBD sewing constraint with pin
    let mut pbd_pos = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0]];
    let pbd_inv = [0.0, 1.0];
    let pbd_n = apply_cloth_sewing_constraints(&mut pbd_pos, &pbd_inv, &[SewingEdge { a: 0, b: 1 }], 0.5, 0.25).unwrap();

    let sim_p3 = simulate_pressure_cube(3.0, 1.0, 6);
    let sim_n3 = simulate_pressure_cube(-3.0, 1.0, 6);
    let sim_z = simulate_pressure_cube(0.0, 1.0, 6);
    let sim_f2 = simulate_pressure_cube(3.0, 2.0, 6);

    let fmt_sim = |v: &[(usize, f64)]| -> String {
        let items: Vec<String> = v.iter().map(|(f, vol)| format!("[{},{:.9}]", f, vol)).collect();
        format!("[{}]", items.join(","))
    };

    println!(
        "{{\"cube_verts\":{},\"f_p3\":{},\"f_n3\":{},\"f_z\":{},\"f_f2\":{},\"p_eff_big\":{:.12},\"p_eff_small\":{:.12},\"p_eff_quad\":{:.12},\"f_quad\":{},\"sf_2\":{},\"sf_20\":{},\"sf_0\":{},\"pbd_n\":{},\"pbd_pos\":{},\"sim_p3\":{},\"sim_n3\":{},\"sim_z\":{},\"sim_f2\":{}}}",
        fmt_vecs(&cube.vertices),
        fmt_vecs(&f_p3),
        fmt_vecs(&f_n3),
        fmt_vecs(&f_z),
        fmt_vecs(&f_f2),
        p_eff_big,
        p_eff_small,
        p_eff_quad,
        fmt_vecs(&f_quad),
        fmt_vecs(&sf_2),
        fmt_vecs(&sf_20),
        fmt_vecs(&sf_0),
        pbd_n,
        fmt_vecs(&pbd_pos),
        fmt_sim(&sim_p3),
        fmt_sim(&sim_n3),
        fmt_sim(&sim_z),
        fmt_sim(&sim_f2),
    );
}
