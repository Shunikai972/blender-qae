use aether_render::sky_nishita::{NishitaMode, NishitaParams, NishitaSkyState};
use std::f32::consts::{FRAC_PI_2, PI};

fn dir_from_elev_az(elev_deg: f32, az_deg: f32) -> [f32; 3] {
    let e = elev_deg.to_radians();
    let a = az_deg.to_radians();
    let (se, ce) = e.sin_cos();
    let (sa, ca) = a.sin_cos();
    [ce * ca, ce * sa, se]
}

fn sun_dir_for(elev_deg: f32, rot_deg: f32) -> [f32; 3] {
    let e = elev_deg.to_radians();
    let r = (2.0 * PI - (rot_deg.to_radians() % (2.0 * PI))) % (2.0 * PI);
    let theta = e - FRAC_PI_2;
    let phi = r - FRAC_PI_2;
    [theta.sin() * phi.cos(), theta.sin() * phi.sin(), theta.cos()]
}

fn main() {
    let elev_deg = 25.0_f32;
    let rot_deg = 35.0_f32;
    let base_ms = NishitaParams {
        mode: NishitaMode::MultipleScattering,
        sun_disc: true,
        sun_size: 1.5_f32.to_radians(),
        sun_intensity: 0.8,
        sun_elevation: elev_deg.to_radians(),
        sun_rotation: rot_deg.to_radians(),
        altitude: 1200.0,
        air_density: 1.1,
        aerosol_density: 1.4,
        ozone_density: 1.5,
    };
    let ms = NishitaSkyState::new(base_ms);
    let ms_nodisc = NishitaSkyState::new(NishitaParams { sun_disc: false, ..base_ms });
    let ss = NishitaSkyState::new(NishitaParams {
        mode: NishitaMode::SingleScattering,
        sun_disc: false,
        altitude: 500.0,
        air_density: 1.0,
        aerosol_density: 1.2,
        ozone_density: 1.3,
        ..base_ms
    });
    let ss_disc = NishitaSkyState::new(NishitaParams {
        mode: NishitaMode::SingleScattering,
        sun_disc: true,
        sun_size: 2.0_f32.to_radians(),
        sun_intensity: 0.6,
        sun_elevation: 35.0_f32.to_radians(),
        sun_rotation: 120.0_f32.to_radians(),
        altitude: 2500.0,
        air_density: 0.9,
        aerosol_density: 0.8,
        ozone_density: 1.1,
    });
    let ms_high = NishitaSkyState::new(NishitaParams {
        mode: NishitaMode::MultipleScattering,
        sun_disc: false,
        sun_elevation: 5.0_f32.to_radians(),
        sun_rotation: 200.0_f32.to_radians(),
        altitude: 12000.0,
        air_density: 1.0,
        aerosol_density: 0.5,
        ozone_density: 2.0,
        ..base_ms
    });

    let sun_v = sun_dir_for(elev_deg, rot_deg);
    let sun_ss = sun_dir_for(35.0, 120.0);
    let cases: Vec<(&str, [f32; 3])> = vec![
        ("ms_zenith", ms_nodisc.eval_rgb([0.0, 0.0, 1.0])),
        ("ms_horizon", ms_nodisc.eval_rgb(dir_from_elev_az(5.0, 140.0))),
        ("ms_near_sun", ms_nodisc.eval_rgb(dir_from_elev_az(25.0, 50.0))),
        ("ms_below_horizon", ms_nodisc.eval_rgb(dir_from_elev_az(-10.0, 220.0))),
        ("ms_sun_disc", ms.eval_rgb(sun_v)),
        ("ms_high_alt_sunset", ms_high.eval_rgb(dir_from_elev_az(8.0, 250.0))),
        ("ss_zenith", ss.eval_rgb([0.0, 0.0, 1.0])),
        ("ss_horizon", ss.eval_rgb(dir_from_elev_az(6.0, 110.0))),
        ("ss_below_horizon", ss.eval_rgb(dir_from_elev_az(-12.0, 20.0))),
        ("ss_sun_disc", ss_disc.eval_rgb(sun_ss)),
    ];
    print!("{{");
    for (i, (name, rgb)) in cases.iter().enumerate() {
        if i > 0 { print!(", "); }
        print!("\"{}\": [{:.9}, {:.9}, {:.9}]", name, rgb[0], rgb[1], rgb[2]);
    }
    println!("}}");
}
