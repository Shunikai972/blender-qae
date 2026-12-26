use aether_compositor::{codex_context::defocus_scaled, ImageBuffer};

fn main() {
    let mut input = ImageBuffer::solid(8, 8, [0.0; 4]);
    let mut varying = ImageBuffer::solid(8, 8, [0.0; 4]);
    for y in 0..8 {
        for x in 0..8 {
            input.pixels[(y * 8 + x) as usize] = if x == 4 && y == 4 {
                [1.0, 0.2, 0.4, 1.0]
            } else {
                [x as f32 / 8.0, y as f32 / 8.0, 0.1, 1.0]
            };
            let v = (x % 4) as f32 * 0.5;
            varying.pixels[(y * 8 + x) as usize] = [v, v, v, 1.0];
        }
    }
    let zero = ImageBuffer::solid(8, 8, [0.0; 4]);
    let unit = ImageBuffer::solid(8, 8, [0.5; 4]);
    let fractional = ImageBuffer::solid(8, 8, [0.75; 4]);
    let clamped = ImageBuffer::solid(8, 8, [2.0; 4]);
    let maxless1 = ImageBuffer::solid(8, 8, [1.0; 4]);
    let cases = [
        ("zero", 3.0, 2.0, &zero),
        ("unit", 3.0, 2.0, &unit),
        ("fractional", 3.0, 2.0, &fractional),
        ("varying", 3.0, 2.0, &varying),
        ("clamped", 3.0, 2.0, &clamped),
        ("maxless1", 0.75, 2.0, &maxless1),
    ];
    let mut rows = Vec::new();
    for (name, max_radius, z_scale, depth) in cases {
        let out = defocus_scaled(&input, depth, z_scale, max_radius, 0, 0.0).unwrap();
        assert_eq!((out.width, out.height), (8, 8));
        assert_eq!(out.pixels.len(), 64);
        assert!(out.pixels.iter().flatten().all(|v| v.is_finite()));
        rows.push(format!("\"{}\":{:?}", name, out.pixels));
    }
    println!("{{{}}}", rows.join(","));
}
