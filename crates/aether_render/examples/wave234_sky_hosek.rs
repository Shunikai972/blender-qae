//! Wave 234 differential harness: pure-Rust Hosek-Wilkie physical sky (`sky_hosek.rs`)
//! evaluated directly against Blender 5.2.2 LTS `ShaderNodeTexSky(sky_type='HOSEK_WILKIE')`
//! and baked into a `GpuEnvMap` equirectangular HDRI on Vulkan.

use aether_render::sky_hosek::HosekSkyState;

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave234_sky_hosek <out.json>".into());
    }
    let sun1 = [0.42f32, -0.51, 0.75];
    let st1 = HosekSkyState::from_sun_dir(sun1, 2.2, 0.3);
    let sun2 = [-0.65f32, 0.32, 0.68];
    let st2 = HosekSkyState::from_sun_dir(sun2, 5.5, 0.75);
    let sun_low = [0.85f32, -0.45, 0.25];
    let st_low = HosekSkyState::from_sun_dir(sun_low, 3.0, 0.2);

    let env = st1.bake_equirect(32, 16);
    assert!(env.iter().all(|c| c.iter().all(|v| v.is_finite() && *v >= 0.0)));
    let cases = [
        ("hosek_zenith_t22", st1.eval_rgb([0.0, 0.0, 1.0])),
        ("hosek_near_sun_t22", st1.eval_rgb([0.45, -0.45, 0.77])),
        ("hosek_horizon_t22", st1.eval_rgb([0.8, 0.58, 0.15])),
        ("hosek_opposite_t55", st2.eval_rgb([0.7, -0.4, 0.58])),
        ("hosek_low_sun_horizon", st_low.eval_rgb([0.92, -0.35, 0.18])),
        ("hosek_bake_finite_ok", [1.0, 1.0, 1.0]),
    ];
    let mut s = String::from("{");
    for (i, (k, v)) in cases.iter().enumerate() {
        if i > 0 { s.push(','); }
        s.push_str(&format!("\"{k}\":[{},{},{}]", v[0], v[1], v[2]));
    }
    s.push('}');
    std::fs::write(&args[1], s).map_err(|e| e.to_string())
}
