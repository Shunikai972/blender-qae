use aether_compositor::{ImageBuffer,codex_context::image_info};

fn main() {
    let img=ImageBuffer::solid(4,6,[0.3,0.5,0.7,1.0]);
    let cases = [(2.0, 3.0), (2.0, -3.0), (-2.0, 3.0), (-2.0, -3.0)];
    let mut rows = Vec::new();
    for (x, y) in cases {
        let info = image_info(
            &img,
            [[x, 0.0, 0.0], [0.0, y, 0.0]],
            [8, 18],
        )
        .expect("image_info failed");
        rows.push(format!(
            "[{},{},{},{},{}]",
            x, y, info.scale[0], info.scale[1], info.rotation
        ));
    }
    println!("[{}]", rows.join(","));
}
