#![forbid(unsafe_code)]
//! Wave 271 SMAA differential compositor runner (`AntiAliasing` + `Zcombine` with `Anti-Alias=True`).
use aether_compositor::blender_ops_w271_smaa::{blender_anti_aliasing, blender_z_combine_aa};
use aether_compositor::ImageBuffer;

fn print_buf(buf: &ImageBuffer) {
    print!("[");
    for (i, p) in buf.pixels.iter().enumerate() {
        if i > 0 {
            print!(",");
        }
        print!("[{},{},{},{}]", p[0], p[1], p[2], p[3]);
    }
    print!("]");
}

fn main() {
    let w = 16u32;
    let h = 16u32;
    let mut img = vec![[0.05f32, 0.08, 0.12, 1.0]; (w * h) as usize];
    let mut b = vec![[0.1f32, 0.7, 0.2, 0.6]; (w * h) as usize];
    let mut za = vec![5.0f32; (w * h) as usize];
    let zb = vec![3.0f32; (w * h) as usize];
    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) as usize;
            // Diagonal staircase + L-corner to trigger orthogonal, diagonal, and corner SMAA paths.
            if (x * 3 > y * 2 + 4) || (x >= 2 && x <= 5 && y >= 10 && y <= 14) {
                img[idx] = [0.95, 0.85, 0.35, 1.0];
                za[idx] = 1.0;
            }
            if (x + y) % 5 == 0 {
                b[idx] = [0.2, 0.3, 0.9, 0.8];
            }
        }
    }
    let img_buf = ImageBuffer { width: w, height: h, pixels: img };
    let b_buf = ImageBuffer { width: w, height: h, pixels: b };
    let (zc_aa_no_a, zc_aa_d) = blender_z_combine_aa(&img_buf, &za, &b_buf, &zb, false).unwrap();
    let (zc_aa_use_a, _) = blender_z_combine_aa(&img_buf, &za, &b_buf, &zb, true).unwrap();

    let entries: Vec<(&str, ImageBuffer)> = vec![
        ("aa_default", blender_anti_aliasing(&img_buf, 0.2, 2.0, 0.25).unwrap()),
        ("aa_sharp_corners", blender_anti_aliasing(&img_buf, 0.1, 1.5, 0.0).unwrap()),
        ("aa_round_corners", blender_anti_aliasing(&img_buf, 0.1, 2.5, 1.0).unwrap()),
        ("z_combine_aa_no_alpha", zc_aa_no_a),
        ("z_combine_aa_use_alpha", zc_aa_use_a),
        ("z_combine_aa_depth", zc_aa_d),
    ];

    print!("{{");
    for (i, (k, buf)) in entries.iter().enumerate() {
        if i > 0 {
            print!(",");
        }
        print!("\"{k}\":");
        print_buf(buf);
    }
    println!("}}");
}
