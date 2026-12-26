//! Wave 202 differential harness: emit exact Cycles-compatible `Cryptomatte` (`MurmurHash3_32`,
//! JSON manifest, `CryptoObject00..02`), rigid **Object Motion Blur** coverage, and combined
//! object/camera **Motion Vectors** as JSON for verification against Blender 5.2.2 LTS.

use aether_geometry::Mesh;
use aether_render::gpu::cryptomatte::{
    cryptomatte_name_to_id, render_gpu_motion_blur_and_cryptomatte, GpuAnimatedObject,
    GpuMotionCryptoConfig,
};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 2 {
        return Err("Usage: wave202_cryptomatte_motion_blur <out.json>".into());
    }
    let names = [
        "HeroCube",
        "BgWall",
        "Cube",
        "Suzanne_01",
        "aether.armor.left",
        "unicode_é_π",
        "",
        "x",
        "ab",
        "abc",
        "abcd",
        "abcde",
    ];
    let hashes: Vec<String> = names
        .iter()
        .map(|n| {
            let (raw, fid) = cryptomatte_name_to_id(n);
            format!(
                "{{\"name\":{n:?},\"raw_u32\":{raw},\"float_hex\":\"{:08x}\",\"float_val\":{fid:.9e}}}",
                fid.to_bits()
            )
        })
        .collect();

    let hero = Mesh::create_box("HeroCube", [1.0, 1.0, 1.0]);
    let wall = Mesh::create_box("BgWall", [10.0, 0.4, 6.0]);
    let objs = [
        GpuAnimatedObject {
            name: "HeroCube",
            mesh: &hero,
            albedo: [0.9, 0.25, 0.2],
            pos_start: [-1.0, 0.0, 0.0],
            pos_end: [1.0, 0.0, 0.0],
            rot_start_quat: [0.0, 0.0, 0.0, 1.0],
            rot_end_quat: [0.0, 0.0, 0.0, 1.0],
        },
        GpuAnimatedObject {
            name: "BgWall",
            mesh: &wall,
            albedo: [0.25, 0.35, 0.8],
            pos_start: [0.0, 2.0, 0.0],
            pos_end: [0.0, 2.0, 0.0],
            rot_start_quat: [0.0, 0.0, 0.0, 1.0],
            rot_end_quat: [0.0, 0.0, 0.0, 1.0],
        },
    ];
    let (w, h) = (96u32, 54u32);
    // Static t=0 scene (matches Blender crisp frame 1 Cryptomatte)
    let cfg_static = GpuMotionCryptoConfig {
        width: w,
        height: h,
        samples_per_pixel: 32,
        seed: 202,
        cam_pos_start: [0.0, -5.0, 0.0],
        cam_target_start: [0.0, 0.0, 0.0],
        cam_pos_end: [0.0, -5.0, 0.0],
        cam_target_end: [0.0, 0.0, 0.0],
        fov_deg: 50.0,
        shutter: 0.0,
        cryptomatte_ranks: 3,
        sun_dir: [0.3, -0.5, 0.8],
        sun_intensity: 3.0,
    };
    let out_static = render_gpu_motion_blur_and_cryptomatte(&objs, &cfg_static)?;
    // Moving shutter t in [0, 1] (frame 1 -> frame 2)
    let mut cfg_mb = cfg_static.clone();
    cfg_mb.samples_per_pixel = 128;
    cfg_mb.shutter = 1.0;
    let out_mb = render_gpu_motion_blur_and_cryptomatte(&objs, &cfg_mb)?;

    let hero_id = cryptomatte_name_to_id("HeroCube").1.to_bits();
    let wall_id = cryptomatte_name_to_id("BgWall").1.to_bits();
    let row = (h / 2) as usize;
    let sample_xs = [24usize, 32, 40, 48, 56, 64, 72];
    let mut mb_rows = Vec::new();
    let mut static_rows = Vec::new();
    for &x in &sample_xs {
        let idx = row * w as usize + x;
        let get_cov = |ranks: &[Vec<[f32; 4]>], id_bits: u32| -> f32 {
            let mut sum = 0.0f32;
            for rk in ranks {
                let p = rk[idx];
                if p[0].to_bits() == id_bits { sum += p[1]; }
                if p[2].to_bits() == id_bits { sum += p[3]; }
            }
            sum
        };
        static_rows.push(format!(
            "{{\"x\":{x},\"hero_cov\":{:.6},\"wall_cov\":{:.6},\"mv_x\":{:.4},\"mv_y\":{:.4}}}",
            get_cov(&out_static.crypto_ranks, hero_id),
            get_cov(&out_static.crypto_ranks, wall_id),
            out_static.motion_vectors[idx][0],
            out_static.motion_vectors[idx][1]
        ));
        mb_rows.push(format!(
            "{{\"x\":{x},\"hero_cov\":{:.6},\"wall_cov\":{:.6},\"mv_x\":{:.4},\"mv_y\":{:.4}}}",
            get_cov(&out_mb.crypto_ranks, hero_id),
            get_cov(&out_mb.crypto_ranks, wall_id),
            out_mb.motion_vectors[idx][0],
            out_mb.motion_vectors[idx][1]
        ));
    }
    let json = format!(
        "{{\"manifest\":{},\"hashes\":[{}],\"static_center\":[{}],\"mb_center\":[{}]}}",
        out_static.manifest_json,
        hashes.join(","),
        static_rows.join(","),
        mb_rows.join(",")
    );
    std::fs::write(&args[1], json).map_err(|e| e.to_string())?;
    Ok(())
}
