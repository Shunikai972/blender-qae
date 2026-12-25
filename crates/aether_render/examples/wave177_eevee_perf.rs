use aether_geometry::Mesh;
use aether_render::gpu::irradiance_volume::IrradianceVolume;
use aether_render::gpu::ssgi::ShIrradianceProbe;
use aether_render::gpu::viewport::{VulkanViewport, HEIGHT, WIDTH};
use aether_render::gpu::volumetrics::{run_gpu_contact_shadows, run_gpu_volumetrics_shadowed, ContactShadowConfig, VolumetricConfig};
use std::time::Instant;

fn main() {
    let m1 = Mesh::create_box("BoxA", [1.0, 1.0, 1.0]).transformed(aether_math::Mat4::from_translation(aether_math::Vec3::new(-0.9, 0.0, 0.0)));
    let m2 = Mesh::create_box("BoxB", [0.8, 0.8, 0.8]).transformed(aether_math::Mat4::from_translation(aether_math::Vec3::new(0.9, 0.0, 0.0)));
    let mut vp = VulkanViewport::new(&[m1, m2]).unwrap();
    let tris = vec![([-1.0, -2.0, -2.0], [-1.0, 2.0, -2.0], [-1.0, 2.0, 2.0], [2.0, 0.4, 0.2])];
    let vol = IrradianceVolume::bake_from_scene_tris([2, 2, 2], [-1.0, -1.0, -1.0], [1.0, 1.0, 1.0], &tris, [0.1, 0.15, 0.2], 16).unwrap();
    let probe = ShIrradianceProbe::bake_from_samples(&[([0.0, 0.0, 1.0], [0.2, 0.2, 0.25])]);
    let vc = VolumetricConfig {
        width: WIDTH, height: HEIGHT, steps: 16,
        sigma_s: 0.25, sigma_a: 0.1, height_falloff: 0.4, base_height: 0.0,
        anisotropy: 0.4, max_dist: 4.0, sun_intensity: 1.5, ambient_intensity: 0.2,
        sun_dir: [0.45, -0.8, 0.65], scatter_color: [0.8, 0.9, 1.0], sun_color: [1.0, 0.95, 0.85],
    };

    let t0 = Instant::now();
    let (_, h1) = vp.render_with_eevee_stack_full(0.4, 0.3, 1.0, [0.0, 0.0], true, [0.8; 3], 0.2, 0.4, 0.5, 0.3, probe, Some(&vol), Some(vc), 0.5, None).unwrap();
    let cold_ms = t0.elapsed().as_secs_f64() * 1000.0;

    let mut warm_ms = Vec::new();
    let mut hist = h1;
    for _ in 0..5 {
        let t = Instant::now();
        let (_, hn) = vp.render_with_eevee_stack_full(0.4, 0.3, 1.0, [0.0, 0.0], true, [0.8; 3], 0.2, 0.4, 0.5, 0.3, probe, Some(&vol), Some(vc), 0.5, Some(&hist)).unwrap();
        warm_ms.push(t.elapsed().as_secs_f64() * 1000.0);
        hist = hn;
    }
    let avg_warm_ms = warm_ms.iter().sum::<f64>() / warm_ms.len() as f64;

    let _ = vp.render_with_eevee_stack_live(0.4, 0.3, 1.0, [0.0, 0.0], true, [0.8; 3], 0.2, 0.4, 0.5, 0.3, probe, Some(&vol), Some(vc), 0.5, true).unwrap();
    let mut live_ms = Vec::new();
    for _ in 0..10 {
        let t = Instant::now();
        let _ = vp.render_with_eevee_stack_live(0.4, 0.3, 1.0, [0.0, 0.0], true, [0.8; 3], 0.2, 0.4, 0.5, 0.3, probe, Some(&vol), Some(vc), 0.5, false).unwrap();
        live_ms.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let avg_live_ms = live_ms.iter().sum::<f64>() / live_ms.len() as f64;

    // Contact shadows & shadowed volumetrics smoke timing (256x144)
    let (cw, ch) = (256u32, 144u32);
    let n = (cw * ch) as usize;
    let col = vec![[1.0; 3]; n];
    let nd = vec![[0.0, 0.0, 1.0, 4.0]; n];
    let pd = vec![[0.0, 4.0, 0.0, 4.0]; n];
    let cs_cfg = ContactShadowConfig { width: cw, height: ch, steps: 8, max_px: 12.0, thickness: 1.5, bias: 0.05, strength: 0.8, light_dir_screen: [1.0, 0.0, 0.0] };
    let _ = run_gpu_contact_shadows(&cs_cfg, &col, &nd).unwrap();
    let t_cs = Instant::now();
    let _ = run_gpu_contact_shadows(&cs_cfg, &col, &nd).unwrap();
    let cs_ms = t_cs.elapsed().as_secs_f64() * 1000.0;

    let mut vc2 = vc; vc2.width = cw; vc2.height = ch;
    let _ = run_gpu_volumetrics_shadowed(&vc2, 8, [1.0, 0.0], 12.0, 2.0, &col, &pd).unwrap();
    let t_vs = Instant::now();
    let _ = run_gpu_volumetrics_shadowed(&vc2, 8, [1.0, 0.0], 12.0, 2.0, &col, &pd).unwrap();
    let vs_ms = t_vs.elapsed().as_secs_f64() * 1000.0;

    let cs_live_cfg = ContactShadowConfig { width: WIDTH, height: HEIGHT, steps: 8, max_px: 12.0, thickness: 1.5, bias: 0.05, strength: 0.8, light_dir_screen: [0.45, -0.8, 0.0] };
    let _ = vp.render_with_eevee_stack_live_ex(0.4, 0.3, 1.0, [0.0, 0.0], true, [0.8; 3], 0.2, 0.4, 0.5, 0.3, probe, Some(&vol), Some(vc), Some(cs_live_cfg), 8, [0.45, -0.8], 12.0, 2.0, 0.5, true).unwrap();
    let mut live_ex_ms = Vec::new();
    for _ in 0..10 {
        let t = Instant::now();
        let _ = vp.render_with_eevee_stack_live_ex(0.4, 0.3, 1.0, [0.0, 0.0], true, [0.8; 3], 0.2, 0.4, 0.5, 0.3, probe, Some(&vol), Some(vc), Some(cs_live_cfg), 8, [0.45, -0.8], 12.0, 2.0, 0.5, false).unwrap();
        live_ex_ms.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    let avg_live_ex_ms = live_ex_ms.iter().sum::<f64>() / live_ex_ms.len() as f64;

    println!(
        "{{\"adapter\":\"{}\",\"res\":\"{}x{}\",\"cold_eevee_ms\":{:.2},\"warm_eevee_ms\":{:.2},\"live_eevee_ms\":{:.2},\"live_eevee_cs_godrays_ms\":{:.2},\"contact_shadows_ms\":{:.2},\"shadowed_vol_ms\":{:.2}}}",
        vp.adapter_name, WIDTH, HEIGHT, cold_ms, avg_warm_ms, avg_live_ms, avg_live_ex_ms, cs_ms, vs_ms
    );
}
