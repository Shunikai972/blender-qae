use aether_ui::font_metrics::{wrap_lines, FontMetrics};
use serde_json::json;
use std::fs;

fn main() {
    let path = std::env::args().nth(1).expect("ttf path");
    let bytes = fs::read(path).unwrap();
    let fm = FontMetrics::parse_sfnt(&bytes).unwrap();
    let wrapped = wrap_lines("aether blender parity engine test", 14);
    println!("{}", json!({
        "units_per_em": fm.units_per_em,
        "ascender": fm.ascender,
        "descender": fm.descender,
        "line_gap": fm.line_gap,
        "advances_len": fm.advances.len(),
        "line_height_16": fm.line_height_px(16.0),
        "wrapped": wrapped,
    }));
}
