#![forbid(unsafe_code)]
//! Extract only the structure dictionary. No scene records, pointers or UI state.
use aether_dna::BlendFile;
fn main() {
    let mut args = std::env::args_os().skip(1);
    let doc = BlendFile::open(std::path::Path::new(&args.next().expect("source.blend"))).unwrap();
    let dna = doc.blocks.iter().find(|b| b.code == "DNA1").unwrap();
    let data = &doc.raw[dna.data_offset..dna.data_offset + dna.len];
    assert!(data.starts_with(b"SDNANAME"));
    assert!(doc.raw.starts_with(b"BLENDER17-01v0502"));
    std::fs::write(args.next().expect("schema.sdna"), data).unwrap();
    println!("SDNA bytes {}", data.len());
    for name in std::env::args().skip(3) {
        if let Some(s) = doc.sdna.get_struct(&name) {
            println!(
                "{name}: {}",
                s.fields
                    .iter()
                    .map(|f| f.field_name.as_str())
                    .collect::<Vec<_>>()
                    .join(" ")
            );
        }
    }
}
