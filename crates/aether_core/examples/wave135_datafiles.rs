#![forbid(unsafe_code)]
//! Wave 135: Parse real Blender 5.2.2 LTS production `blender.mo` and `.cube` 3D LUTs.
use aether_core::{Lut3D, MoCatalog};
use std::path::Path;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mo_path = Path::new(&args[1]);
    let lut_path = Path::new(&args[2]);

    let mo_bytes = std::fs::read(mo_path).expect("read blender.mo");
    let cat = MoCatalog::parse(&mo_bytes).expect("parse blender.mo");
    let t_mesh = cat.translate("Mesh");
    let t_render = cat.translate("Render");
    let t_scene = cat.translate("Scene");
    let t_save = cat.translate("Save");

    let lut_text = std::fs::read_to_string(lut_path).expect("read .cube");
    let lut = Lut3D::parse_cube(&lut_text).expect("parse .cube");
    let s_mid = lut.sample([0.5, 0.5, 0.5]);
    let s_hi = lut.sample([0.9, 0.4, 0.1]);

    let esc = |s: &str| s.replace('\\', "\\\\").replace('"', "\\\"");
    println!(
        "{{\"mo_count\":{},\"tr\":{{\"Mesh\":\"{}\",\"Render\":\"{}\",\"Scene\":\"{}\",\"Save\":\"{}\"}},\"lut_size\":{},\"lut_mid\":{s_mid:?},\"lut_hi\":{s_hi:?}}}",
        cat.messages.len(),
        esc(t_mesh),
        esc(t_render),
        esc(t_scene),
        esc(t_save),
        lut.size
    );
}
