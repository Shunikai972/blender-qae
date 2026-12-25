use aether_render::oidn::{denoise_hdr_rgb, denoise_srgb_rgba8};
use std::path::Path;
fn main() {
    let mut seed = 42u32;
    let mut data = Vec::new();
    for i in 0..96 * 96 {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let x = 96 + (seed >> 26) as u8;
        data.extend([x, x, x, i as u8]);
    }
    let out = denoise_srgb_rgba8(Path::new("target/oidn/aether-oidn.exe"), 96, 96, &data).unwrap();
    let mse = |buf: &[u8]| {
        buf.chunks_exact(4)
            .map(|p| (p[0] as f64 - 127.5).powi(2))
            .sum::<f64>()
            / 9216.
    };
    assert!(data
        .chunks_exact(4)
        .zip(out.chunks_exact(4))
        .all(|(a, b)| a[3] == b[3]));
    println!("MSE {} -> {}", mse(&data), mse(&out));
    assert!(mse(&out) < mse(&data));
    let helper = Path::new("target/oidn/aether-oidn.exe");
    let clean: Vec<_> = (0..96 * 96)
        .map(|i| if i % 96 < 48 { 0.25f32 } else { 4.0 })
        .collect();
    let noisy: Vec<_> = clean
        .iter()
        .zip(data.chunks_exact(4))
        .map(|(c, p)| [c * p[0] as f32 / 127.5; 3])
        .collect();
    let albedo: Vec<_> = clean.iter().map(|c| [c / 4.; 3]).collect();
    let normals = vec![[0., 0., 1.]; clean.len()];
    let error = |values: &[[f32; 3]]| {
        values
            .iter()
            .zip(&clean)
            .map(|(p, c)| (p[0] - c).powi(2))
            .sum::<f32>()
            / clean.len() as f32
    };
    for (a, n) in [
        (None, None),
        (Some(&albedo[..]), None),
        (Some(&albedo[..]), Some(&normals[..])),
    ] {
        let result = denoise_hdr_rgb(helper, 96, 96, &noisy, a, n).unwrap();
        assert_eq!(result.len(), clean.len());
        assert!(result.iter().any(|p| p[0] > 3.));
        println!(
            "HDR albedo={} normals={} MSE {} -> {}",
            a.is_some(),
            n.is_some(),
            error(&noisy),
            error(&result)
        );
        assert!(error(&result) < error(&noisy));
    }
}
