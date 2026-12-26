use aether_compositor::{ImageBuffer,codex_context::{keying,KeySettings}};

fn main() {
    let mut pixels = Vec::new();
    for _ in 0..8 {
        for x in 0..8 {
            pixels.push(if x < 4 { [0.1, 0.9, 0.1, 1.] } else { [0.9, 0.1, 0.1, 1.] });
        }
    }
    let img = ImageBuffer { width: 8, height: 8, pixels };
    let key = ImageBuffer::solid(8, 8, [0.1, 0.9, 0.1, 1.0]);
    let mut rows = Vec::new();
    for (name, tol) in [("1.0", 1.0), ("2.0", 2.0)] {
        let s = KeySettings { edge_radius: 1, tolerance: tol, ..Default::default() };
        let out = keying(&img, &key, None, None, &s).unwrap();
        assert_eq!((out.edges.width, out.edges.height), (8, 8));
        assert!(out.edges.pixels.iter().all(|p| p[0].is_finite()));
        let reds: Vec<f32> = out.edges.pixels.iter().map(|p| p[0]).collect();
        rows.push(format!("\"{name}\":{:?}", reds));
    }
    println!("{{{}}}", rows.join(","));
}
