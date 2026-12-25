use aether_dna::{extract_blend_thumbnail, BlendFile};
use std::env;
use std::path::Path;

fn main() {
    let path = env::args().nth(1).expect("usage: wave144_thumb <file.blend>");
    let bf = BlendFile::open(Path::new(&path)).expect("open blend");
    let has_test = bf.blocks.iter().any(|b| b.code == "TEST");
    match extract_blend_thumbnail(&bf) {
        Some(t) => {
            let sum: u64 = t.rgba.iter().map(|&b| b as u64).sum();
            let first: [u8; 4] = [t.rgba[0], t.rgba[1], t.rgba[2], t.rgba[3]];
            println!(
                "{{\"has_test\":{},\"width\":{},\"height\":{},\"bytes\":{},\"checksum\":{},\"first_px\":{:?}}}",
                has_test, t.width, t.height, t.rgba.len(), sum, first
            );
        }
        None => {
            println!("{{\"has_test\":{},\"decoded\":false}}", has_test);
        }
    }
}
