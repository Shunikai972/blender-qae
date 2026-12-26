use aether_compositor::{ImageBuffer,codex_context::id_mask};

fn main() {
    let xs = [-2., -0.5, -0.49, 0., 0.49, 0.5, 0.51, 0.99,
              1., 1.49, 1.5, 1.51, 2., 2.49, 2.5, 3.];
    let mut input = ImageBuffer { width: 16, height: 16, pixels: vec![] };
    for y in 0..16 {
        for x in 0..16 {
            let v = xs[(x + y) % 16];
            input.pixels.push([v, v, v, 1.0]);
        }
    }
    let mut cases = String::new();
    for (index, aa) in [(0, false), (1, false), (2, false), (1, true)] {
        let out = id_mask(&input, index, aa).unwrap();
        assert_eq!((out.width, out.height, out.pixels.len()), (16, 16, 256));
        assert!(out.pixels.iter().all(|p| p.iter().all(|v| v.is_finite())));
        let rows: Vec<Vec<f32>> = (0..16).map(|y| {
            (0..16).map(|x| out.pixels[y * 16 + x][0]).collect()
        }).collect();
        if !cases.is_empty() { cases.push(','); }
        cases.push_str(&format!("{{\"index\":{},\"aa\":{},\"width\":16,\"height\":16,\"rows\":{:?}}}", index, aa, rows));
    }
    println!("{{\"cases\":[{}]}}", cases);
}
