#![forbid(unsafe_code)]
//! Wave 280 runner for `aether_volumes`: analytic PDE/conservation invariants for gas advection,
//! MAC pressure projection (open, closed, obstacle), FLIP marker reseeding & SDF reconstruction,
//! plus mesh-to-SDF Surface Nets geometry exported for live Blender 5.2.2 LTS OpenVDB comparison.
use aether_geometry::Mesh;
use aether_volumes::{
    gas::{GasFire, GasSettings},
    mac::{Cell, FlipLiquid, FlipSettings, LiquidParticle, MacGrid},
    SparseSdfGrid,
};
use std::f64::consts::PI;

fn div_inf(g: &MacGrid) -> f64 {
    let d = g.dims();
    let h = g.voxel_size();
    let mut mx = 0.0f64;
    for z in 0..d[2] {
        for y in 0..d[1] {
            for x in 0..d[0] {
                if g.cell([x, y, z]) != Some(Cell::Liquid) {
                    continue;
                }
                let mut s = 0.0f64;
                for a in 0..3 {
                    let mut r = [x, y, z];
                    r[a] += 1;
                    s += (g.face(a, r).unwrap() - g.face(a, [x, y, z]).unwrap()) / h;
                }
                mx = mx.max(s.abs());
            }
        }
    }
    mx
}

fn com_z(g: &GasFire) -> f64 {
    let d = g.grid.dims();
    let h = g.grid.voxel_size();
    let mut num = 0.0;
    let mut den = 0.0;
    for (i, &val) in g.density.iter().enumerate() {
        let z = i / (d[0] * d[1]);
        num += val * (z as f64 + 0.5) * h;
        den += val;
    }
    if den > 0.0 { num / den } else { 0.0 }
}

fn make_uv_sphere(radius: f64, segs: usize, rings: usize) -> Mesh {
    let mut verts = Vec::new();
    let mut faces = Vec::new();
    verts.push([0.0, 0.0, radius]);
    for r in 1..rings {
        let theta = PI * (r as f64) / (rings as f64);
        let z = radius * theta.cos();
        let sin_t = theta.sin();
        for s in 0..segs {
            let phi = 2.0 * PI * (s as f64) / (segs as f64);
            verts.push([radius * sin_t * phi.cos(), radius * sin_t * phi.sin(), z]);
        }
    }
    let south = verts.len() as u32;
    verts.push([0.0, 0.0, -radius]);

    for s in 0..segs {
        let a = 1 + s as u32;
        let b = 1 + ((s + 1) % segs) as u32;
        faces.push(aether_geometry::Face { vertices: vec![0, a, b], material_index: 0, smooth: true });
    }
    for r in 0..rings - 2 {
        let row0 = 1 + (r * segs) as u32;
        let row1 = row0 + segs as u32;
        for s in 0..segs {
            let sn = (s + 1) % segs;
            faces.push(aether_geometry::Face {
                vertices: vec![row0 + s as u32, row1 + s as u32, row1 + sn as u32, row0 + sn as u32],
                material_index: 0,
                smooth: true,
            });
        }
    }
    let last_row = 1 + ((rings - 2) * segs) as u32;
    for s in 0..segs {
        let a = last_row + s as u32;
        let b = last_row + ((s + 1) % segs) as u32;
        faces.push(aether_geometry::Face { vertices: vec![a, south, b], material_index: 0, smooth: true });
    }
    Mesh::new("UnitSphere", verts, faces)
}

fn main() {
    let dims = [10usize, 10, 10];
    let h = 0.2f64;
    let dt = 0.05f64;

    let mut open = MacGrid::new(dims, h).unwrap();
    for z in 1..6 {
        for y in 1..9 {
            for x in 1..9 {
                open.set_cell([x, y, z], Cell::Liquid).unwrap();
            }
        }
    }
    open.set_face(0, [5, 5, 3], 1.5).unwrap();
    open.set_face(2, [4, 4, 4], -2.0).unwrap();
    let open_before = div_inf(&open);
    let open_rep = open.project(dt, 1000, 1e-10).unwrap();
    let open_after = div_inf(&open);

    let mut closed = MacGrid::new([8, 8, 8], h).unwrap();
    for z in 0..8 {
        for y in 0..8 {
            for x in 0..8 {
                let wall = [x, y, z].contains(&0) || [x, y, z].contains(&7);
                closed.set_cell([x, y, z], if wall { Cell::Solid } else { Cell::Liquid }).unwrap();
            }
        }
    }
    closed.set_face(0, [4, 3, 3], 2.5).unwrap();
    closed.set_face(1, [2, 4, 5], -1.8).unwrap();
    closed.set_face(2, [5, 2, 4], 1.2).unwrap();
    let closed_before = div_inf(&closed);
    let closed_rep = closed.project(dt, 1000, 1e-10).unwrap();
    let closed_after = div_inf(&closed);
    let mut wall_leak = 0.0f64;
    for y in 0..8 {
        for z in 0..8 {
            wall_leak = wall_leak
                .max(closed.face(0, [1, y, z]).unwrap().abs())
                .max(closed.face(0, [7, y, z]).unwrap().abs());
        }
    }

    let mut obs = MacGrid::new(dims, h).unwrap();
    for z in 0..dims[2] {
        for y in 0..dims[1] {
            for x in 0..dims[0] {
                let is_wall = [x, y, z].contains(&0) || [x, y, z].contains(&9);
                let is_box = (4..=5).contains(&x) && (4..=5).contains(&y) && (4..=5).contains(&z);
                obs.set_cell([x, y, z], if is_wall || is_box { Cell::Solid } else { Cell::Liquid }).unwrap();
            }
        }
    }
    obs.set_face(0, [3, 4, 4], 1.4).unwrap();
    obs.set_face(2, [6, 5, 6], -0.9).unwrap();
    let obs_rep = obs.project(dt, 1000, 1e-10).unwrap();
    let obs_after = div_inf(&obs);

    let mut gg = MacGrid::new([10, 10, 14], 0.25).unwrap();
    for z in 0..14 {
        for y in 0..10 {
            for x in 0..10 {
                let wall = x == 0 || x == 9 || y == 0 || y == 9 || z == 0 || z == 13;
                let block = x == 5 && y == 5 && z == 5;
                if wall || block {
                    gg.set_cell([x, y, z], Cell::Solid).unwrap();
                }
            }
        }
    }
    let mut gas = GasFire::new(gg).unwrap();
    gas.inject([4, 4, 2], 1.5, 4.0, 0.0).unwrap();
    gas.inject([5, 4, 2], 1.0, 3.0, 0.0).unwrap();
    let mass0 = gas.density.iter().sum::<f64>() * gas.grid.voxel_size().powi(3);
    let com0 = com_z(&gas);
    let mut max_gas_div = 0.0f64;
    let mut min_scalar = f64::INFINITY;
    let mut solid_leak = 0.0f64;
    for _ in 0..30 {
        let r = gas
            .step(GasSettings {
                dt: 1.0 / 60.0,
                density_buoyancy: -0.05,
                thermal_buoyancy: 0.8,
                cooling: 0.0,
                dissipation: 0.0,
                burn_rate: 0.0,
                iterations: 1000,
                ..Default::default()
            })
            .unwrap();
        max_gas_div = max_gas_div.max(r.projection.divergence_after);
        for &v in gas.density.iter().chain(&gas.temperature).chain(&gas.fuel) {
            min_scalar = min_scalar.min(v);
        }
        let d = gas.grid.dims();
        for z in 0..d[2] {
            for y in 0..d[1] {
                for x in 0..d[0] {
                    if gas.grid.cell([x, y, z]) == Some(Cell::Solid) {
                        let i = (z * d[1] + y) * d[0] + x;
                        solid_leak = solid_leak.max(gas.density[i].abs()).max(gas.temperature[i].abs());
                    }
                }
            }
        }
    }
    let mass1 = gas.density.iter().sum::<f64>() * gas.grid.voxel_size().powi(3);
    let com1 = com_z(&gas);

    let mut rx_grid = GasFire::new(MacGrid::new([4, 4, 4], 0.5).unwrap()).unwrap();
    rx_grid.inject([1, 1, 1], 0.0, 2.0, 3.0).unwrap();
    let rx_dt = 0.05;
    let rx_rate = 4.0;
    let rx_rep = rx_grid
        .step(GasSettings {
            dt: rx_dt,
            thermal_buoyancy: 0.0,
            density_buoyancy: 0.0,
            cooling: 0.0,
            dissipation: 0.0,
            burn_rate: rx_rate,
            ignition: 1.0,
            heat_release: 5.0,
            smoke_yield: 0.8,
            iterations: 200,
        })
        .unwrap();
    let expected_burned = 3.0 * (1.0 - (-rx_rate * rx_dt).exp()) * 0.5f64.powi(3);
    let expected_smoke = expected_burned * 0.8;

    let mut cfl_gas = GasFire::new(MacGrid::new([6, 6, 6], 0.25).unwrap()).unwrap();
    cfl_gas.inject([2, 2, 2], 1.0, 0.0, 0.0).unwrap();
    cfl_gas.grid.set_face(0, [2, 2, 2], 50.0).unwrap();
    cfl_gas.grid.set_face(0, [3, 2, 2], 50.0).unwrap();
    let before_frame = cfl_gas.frame;
    let before_density = cfl_gas.density.clone();
    let gas_cfl_rejected = cfl_gas.step(GasSettings { dt: 0.1, ..Default::default() }).is_err()
        && cfl_gas.frame == before_frame
        && cfl_gas.density == before_density;

    let mut fg = MacGrid::new([8, 8, 8], 0.25).unwrap();
    for z in 0..8 {
        for y in 0..8 {
            for x in 0..8 {
                if [x, y, z].contains(&0) || [x, y, z].contains(&7) {
                    fg.set_cell([x, y, z], Cell::Solid).unwrap();
                }
            }
        }
    }
    let mut flip_a = FlipLiquid::new(fg.clone());
    flip_a.add_particle(LiquidParticle { position: [0.85, 0.85, 0.85], velocity: [0.0; 3], id: 1 }).unwrap();
    let mut flip_b = flip_a.clone();
    let reseed_a = flip_a.reseed_markers(4, 8, 0xCAFE_BABE).unwrap();
    let reseed_b = flip_b.reseed_markers(4, 8, 0xCAFE_BABE).unwrap();
    let reseed_deterministic = flip_a.particles.len() == flip_b.particles.len()
        && flip_a.particles.iter().zip(&flip_b.particles).all(|(p, q)| p.id == q.id && p.position == q.position);

    let mut single_flip = FlipLiquid::new(fg.clone());
    let sp = [1.0, 1.0, 1.0];
    let sr = 0.35;
    single_flip.add_particle(LiquidParticle { position: sp, velocity: [0.0; 3], id: 7 }).unwrap();
    let msdf = single_flip.marker_sdf(sr).unwrap();
    let mut marker_sdf_err = 0.0f64;
    for (&(ix, iy, iz), &val) in &msdf.values {
        if val < (2.0 * msdf.voxel_size) as f32 - 1e-6 {
            let p = [ix, iy, iz].map(|i| i as f64 * msdf.voxel_size + msdf.origin[0]);
            let exact = ((p[0] - sp[0]).powi(2) + (p[1] - sp[1]).powi(2) + (p[2] - sp[2]).powi(2)).sqrt() - sr;
            marker_sdf_err = marker_sdf_err.max((val as f64 - exact).abs());
        }
    }

    let mut sim_flip = FlipLiquid::new(fg.clone());
    let mut pid = 1u64;
    for z in 0..2 {
        for y in 0..2 {
            for x in 0..2 {
                sim_flip
                    .add_particle(LiquidParticle {
                        position: [0.6 + x as f64 * 0.2, 0.6 + y as f64 * 0.2, 0.9 + z as f64 * 0.2],
                        velocity: [0.2, 0.0, 0.0],
                        id: pid,
                    })
                    .unwrap();
                pid += 1;
            }
        }
    }
    let mut flip_max_div = 0.0f64;
    let mut flip_ok_bounds = true;
    for _ in 0..4 {
        let rep = sim_flip
            .step(FlipSettings { dt: 1.0 / 24.0, pressure_iterations: 800, pressure_tolerance: 1e-9, ..Default::default() })
            .unwrap();
        flip_max_div = flip_max_div.max(rep.divergence_after_max);
        for p in &sim_flip.particles {
            if p.position.iter().any(|&v| v < 0.25 || v > 1.75) {
                flip_ok_bounds = false;
            }
        }
    }

    let sphere = make_uv_sphere(1.0, 32, 16);
    let analytic_sphere_vol = 4.0 / 3.0 * PI;
    let sdf_coarse = SparseSdfGrid::bake_from_mesh(&sphere, 0.30, 2);
    let sn_coarse = sdf_coarse.extract_surface_nets("SphereC", 0.0);
    let sdf_fine = SparseSdfGrid::bake_from_mesh(&sphere, 0.15, 2);
    let sn_fine = sdf_fine.extract_surface_nets("SphereF", 0.0);
    let sn_fine_bounds = sn_fine.bounds();

    let mut cluster = FlipLiquid::new(MacGrid::new([12, 12, 12], 0.25).unwrap());
    let pts = [
        [1.25, 1.25, 1.25], [1.55, 1.25, 1.25], [1.25, 1.55, 1.25],
        [1.25, 1.25, 1.55], [1.55, 1.55, 1.25], [1.40, 1.40, 1.60],
    ];
    for (i, &p) in pts.iter().enumerate() {
        cluster.add_particle(LiquidParticle { position: p, velocity: [0.0; 3], id: (i + 1) as u64 }).unwrap();
    }
    let cluster_sdf = cluster.marker_sdf(0.45).unwrap();
    let cluster_mesh = cluster_sdf.extract_surface_nets("ClusterSN", 0.0);
    let cluster_bounds = cluster_mesh.bounds();
    let pts_json = pts
        .iter()
        .map(|p| format!("[{},{},{}]", p[0], p[1], p[2]))
        .collect::<Vec<_>>()
        .join(",");

    println!(
        "{{\"mac\":{{\"open_div_before\":{},\"open_div_after\":{},\"open_iters\":{},\"open_residual\":{},\"closed_div_before\":{},\"closed_div_after\":{},\"closed_iters\":{},\"closed_wall_leak\":{},\"obstacle_div_after\":{},\"obstacle_iters\":{}}},\"gas\":{{\"mass_before\":{},\"mass_after\":{},\"mass_abs_err\":{},\"com_z_before\":{},\"com_z_after\":{},\"max_div_after\":{},\"min_scalar\":{},\"solid_leak\":{},\"reaction_burned_err\":{},\"reaction_smoke_err\":{},\"cfl_transactional_rejected\":{}}},\"liquid\":{{\"reseed_before\":{},\"reseed_after\":{},\"reseed_deterministic\":{},\"marker_sdf_max_err\":{},\"flip_particles_after\":{},\"flip_max_div\":{},\"flip_in_bounds\":{}}},\"surface_nets\":{{\"analytic_sphere_vol\":{},\"input_mesh_vol\":{},\"coarse_vs\":0.30,\"coarse_vol\":{},\"fine_vs\":0.15,\"fine_vol\":{},\"fine_min\":[{},{},{}],\"fine_max\":[{},{},{}],\"cluster_pts\":[{}],\"cluster_radius\":0.45,\"cluster_vol\":{},\"cluster_min\":[{},{},{}],\"cluster_max\":[{},{},{}]}}}}",
        open_before, open_after, open_rep.iterations, open_rep.residual,
        closed_before, closed_after, closed_rep.iterations, wall_leak, obs_after, obs_rep.iterations,
        mass0, mass1, (mass1 - mass0).abs(), com0, com1, max_gas_div, min_scalar, solid_leak,
        (rx_rep.fuel_burned - expected_burned).abs(), (rx_rep.smoke_mass_after - expected_smoke).abs(), gas_cfl_rejected,
        reseed_a.before, reseed_a.after, reseed_deterministic && reseed_a.after == reseed_b.after,
        marker_sdf_err, sim_flip.particles.len(), flip_max_div, flip_ok_bounds,
        analytic_sphere_vol, sphere.signed_volume(), sn_coarse.signed_volume(), sn_fine.signed_volume(),
        sn_fine_bounds.min.x, sn_fine_bounds.min.y, sn_fine_bounds.min.z,
        sn_fine_bounds.max.x, sn_fine_bounds.max.y, sn_fine_bounds.max.z,
        pts_json, cluster_mesh.signed_volume(),
        cluster_bounds.min.x, cluster_bounds.min.y, cluster_bounds.min.z,
        cluster_bounds.max.x, cluster_bounds.max.y, cluster_bounds.max.z
    );
}
