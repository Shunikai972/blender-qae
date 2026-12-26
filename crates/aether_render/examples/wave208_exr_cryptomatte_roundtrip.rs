//! Wave 208 round-trip harness: render GPU Cryptomatte + Motion Vectors + Depth + RGB on RX 6600,
//! write a single uncompressed OpenEXR 2.0 multi-layer file using `aether_render::exr_multilayer`,
//! and emit reference JSON so `verify_wave208.py` opens the EXR directly inside Blender 5.2.2 LTS.

use aether_geometry::Mesh;
use aether_render::exr_multilayer::{cryptomatte_header_attrs, write_multilayer_exr, ExrChannel};
use aether_render::gpu::cryptomatte::{
    cryptomatte_name_to_id, render_gpu_motion_blur_and_cryptomatte, GpuAnimatedObject,
    GpuMotionCryptoConfig,
};

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() != 3 {
        return Err("Usage: wave208_exr_cryptomatte_roundtrip <out.exr> <ref.json>".into());
    }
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
    let (w, h) = (64u32, 36u32);
    let cfg = GpuMotionCryptoConfig {
        width: w, height: h, samples_per_pixel: 32, seed: 208,
        cam_pos_start: [0.0, -5.0, 0.0], cam_target_start: [0.0, 0.0, 0.0],
        cam_pos_end: [0.0, -5.0, 0.0], cam_target_end: [0.0, 0.0, 0.0],
        fov_deg: 50.0, shutter: 1.0, cryptomatte_ranks: 3,
        sun_dir: [0.3, -0.5, 0.8], sun_intensity: 3.0,
    };
    let out = render_gpu_motion_blur_and_cryptomatte(&objs, &cfg)?;
    let n = (w * h) as usize;
    let mut r = Vec::with_capacity(n);
    let mut g = Vec::with_capacity(n);
    let mut b = Vec::with_capacity(n);
    let mut mvx = Vec::with_capacity(n);
    let mut mvy = Vec::with_capacity(n);
    let mut mvz = Vec::with_capacity(n);
    let mut mvw = Vec::with_capacity(n);
    for i in 0..n {
        r.push(out.color[i][0]);
        g.push(out.color[i][1]);
        b.push(out.color[i][2]);
        mvx.push(out.motion_vectors[i][0]);
        mvy.push(out.motion_vectors[i][1]);
        // Match Cycles 4-channel Vector pass layout (X, Y, Z, W) so Blender 5.2.2 decodes safely.
        mvz.push(-out.motion_vectors[i][0]);
        mvw.push(-out.motion_vectors[i][1]);
    }
    let mut channels = vec![
        ExrChannel { name: "R".into(), data: r },
        ExrChannel { name: "G".into(), data: g },
        ExrChannel { name: "B".into(), data: b },
        ExrChannel { name: "Depth.Z".into(), data: out.depth.clone() },
        ExrChannel { name: "Vector.X".into(), data: mvx },
        ExrChannel { name: "Vector.Y".into(), data: mvy },
        ExrChannel { name: "Vector.Z".into(), data: mvz },
        ExrChannel { name: "Vector.W".into(), data: mvw },
    ];
    for (rk, plane) in out.crypto_ranks.iter().enumerate() {
        let mut cr = Vec::with_capacity(n);
        let mut cg = Vec::with_capacity(n);
        let mut cb = Vec::with_capacity(n);
        let mut ca = Vec::with_capacity(n);
        for p in plane {
            cr.push(p[0]);
            cg.push(p[1]);
            cb.push(p[2]);
            ca.push(p[3]);
        }
        channels.push(ExrChannel { name: format!("CryptoObject{rk:02}.R"), data: cr });
        channels.push(ExrChannel { name: format!("CryptoObject{rk:02}.G"), data: cg });
        channels.push(ExrChannel { name: format!("CryptoObject{rk:02}.B"), data: cb });
        channels.push(ExrChannel { name: format!("CryptoObject{rk:02}.A"), data: ca });
    }
    let attrs = cryptomatte_header_attrs("CryptoObject", &out.manifest_json);
    let exr_bytes = write_multilayer_exr(w, h, &channels, &attrs)?;
    std::fs::write(&args[1], &exr_bytes).map_err(|e| e.to_string())?;

    let hero_id = cryptomatte_name_to_id("HeroCube").1;
    let wall_id = cryptomatte_name_to_id("BgWall").1;
    // Sample 3 rows/cols in top-down Aether pixel coords (Blender loads bottom-up row `h - 1 - y`).
    let probes = [(20usize, 18usize), (32, 18), (48, 18)];
    let rows: Vec<String> = probes
        .iter()
        .map(|&(x, y)| {
            let idx = y * w as usize + x;
            let p0 = out.crypto_ranks[0][idx];
            format!(
                "{{\"x\":{x},\"y\":{y},\"rgb\":[{:.6},{:.6},{:.6}],\"depth\":{:.6},\"mv\":[{:.6},{:.6}],\"c0_hex\":[\"{:08x}\",\"{:08x}\"],\"c0_cov\":[{:.6},{:.6}]}}",
                out.color[idx][0], out.color[idx][1], out.color[idx][2],
                out.depth[idx],
                out.motion_vectors[idx][0], out.motion_vectors[idx][1],
                p0[0].to_bits(), p0[2].to_bits(),
                p0[1], p0[3]
            )
        })
        .collect();
    let ref_json = format!(
        "{{\"exr_bytes\":{},\"manifest\":{},\"hero_hex\":\"{:08x}\",\"wall_hex\":\"{:08x}\",\"probes\":[{}]}}",
        exr_bytes.len(), out.manifest_json, hero_id.to_bits(), wall_id.to_bits(), rows.join(",")
    );
    std::fs::write(&args[2], ref_json).map_err(|e| e.to_string())?;
    Ok(())
}
