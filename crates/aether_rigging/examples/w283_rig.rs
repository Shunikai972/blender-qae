use aether_math::{Mat4, Transform};
use aether_rigging::constraints_w283::{
    child_of_world, copy_transforms_world, damped_track_world, limit_rotation_world,
    locked_track_world, stretch_to_world, CopyTransformsMix, StretchPlane, StretchToParams,
    StretchVolume, TrackDir,
};

fn fmt_m(name: &str, m: &Mat4) -> String {
    let vals: Vec<String> = m.m.iter().flatten().map(|v| format!("{v:.10}")).collect();
    format!("\"{name}\":[{}]", vals.join(","))
}

fn tr_mat(loc: [f64; 3], rot_xyz: [f64; 3], scale: [f64; 3]) -> Mat4 {
    Transform { location: loc, rotation_euler: rot_xyz, scale }.to_matrix()
}

fn main() {
    let owner = tr_mat([1.0, 2.0, 0.5], [0.2, -0.3, 0.4], [1.2, 0.8, 1.5]);
    let target = tr_mat([3.5, 4.0, 2.5], [0.5, 0.25, -0.6], [1.1, 1.3, 0.9]);
    let inv = tr_mat([-0.5, 0.3, 0.1], [0.1, -0.2, 0.15], [1.0, 1.0, 1.0]);

    let dt_y = damped_track_world(owner, [3.5, 4.0, 2.5], TrackDir::Y, 1.0).unwrap();
    let dt_nz_half = damped_track_world(owner, [3.5, 4.0, 2.5], TrackDir::NegZ, 0.6).unwrap();
    let lt_y_lx = locked_track_world(owner, [3.5, 4.0, 2.5], TrackDir::Y, 0, 1.0).unwrap();
    let lt_nz_ly = locked_track_world(owner, [3.5, 4.0, 2.5], TrackDir::NegZ, 1, 1.0).unwrap();
    let st_xz = stretch_to_world(
        owner,
        [3.5, 4.0, 2.5],
        StretchToParams {
            rest_length: 2.0, bulge: 1.0, use_bulge_min: false, bulge_min: 0.5,
            use_bulge_max: false, bulge_max: 2.0, bulge_smooth: 0.0,
            volume: StretchVolume::Xz, plane: StretchPlane::SwingY,
        },
        1.0,
    ).unwrap();
    let st_px_bmin = stretch_to_world(
        owner,
        [3.5, 4.0, 2.5],
        StretchToParams {
            rest_length: 1.5, bulge: 1.4, use_bulge_min: true, bulge_min: 0.6,
            use_bulge_max: true, bulge_max: 1.8, bulge_smooth: 0.5,
            volume: StretchVolume::X, plane: StretchPlane::PlaneX,
        },
        1.0,
    ).unwrap();
    let st_pz_none = stretch_to_world(
        owner,
        [3.5, 4.0, 2.5],
        StretchToParams {
            rest_length: 3.0, bulge: 0.8, use_bulge_min: false, bulge_min: 0.0,
            use_bulge_max: false, bulge_max: 1.0, bulge_smooth: 0.0,
            volume: StretchVolume::None, plane: StretchPlane::PlaneZ,
        },
        0.75,
    ).unwrap();
    let ct_rep = copy_transforms_world(owner, target, CopyTransformsMix::Replace, 1.0).unwrap();
    let ct_bef = copy_transforms_world(owner, target, CopyTransformsMix::BeforeFull, 1.0).unwrap();
    let ct_aft = copy_transforms_world(owner, target, CopyTransformsMix::AfterFull, 1.0).unwrap();
    let co_full = child_of_world(owner, target, inv, 1.0).unwrap();
    let lr_xyz = limit_rotation_world(
        tr_mat([0.0; 3], [0.9, -0.7, 1.2], [1.0, 1.2, 0.8]),
        [true, true, true],
        [-0.3, -0.2, -0.5],
        [0.4, 0.5, 0.6],
        false,
        1.0,
    ).unwrap();

    let parts = [
        fmt_m("damped_track_y", &dt_y),
        fmt_m("damped_track_negz_06", &dt_nz_half),
        fmt_m("locked_track_y_lockx", &lt_y_lx),
        fmt_m("locked_track_negz_locky", &lt_nz_ly),
        fmt_m("stretch_to_xz_swingy", &st_xz),
        fmt_m("stretch_to_x_planex_clamp", &st_px_bmin),
        fmt_m("stretch_to_none_planez_075", &st_pz_none),
        fmt_m("copy_transforms_replace", &ct_rep),
        fmt_m("copy_transforms_before", &ct_bef),
        fmt_m("copy_transforms_after", &ct_aft),
        fmt_m("child_of_full", &co_full),
        fmt_m("limit_rotation_xyz", &lr_xyz),
    ];
    println!("{{{}}}", parts.join(","));
}
