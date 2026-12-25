use aether_io::exr_deep::{import_exr_deep_multipart, DeepChannelData};
use std::env;
use std::fs;

fn main() {
    let path = env::args().nth(1).expect("usage: wave144_exr_deep <file.exr>");
    let bytes = fs::read(&path).expect("read exr");
    let parts = import_exr_deep_multipart(&bytes).expect("decode deep multipart exr");
    print!("[");
    for (pi, p) in parts.iter().enumerate() {
        if pi > 0 { print!(","); }
        let chs = p.channels.iter().map(|(n, t)| format!("[\"{n}\",{t}]")).collect::<Vec<_>>().join(",");
        let offs = p.offsets.iter().map(|o| o.to_string()).collect::<Vec<_>>().join(",");
        print!(
            "{{\"name\":\"{}\",\"type\":\"{}\",\"w\":{},\"h\":{},\"channels\":[{}],\"offsets\":[{}],\"data\":[",
            p.name, p.part_type, p.width, p.height, chs, offs
        );
        for (ci, d) in p.data.iter().enumerate() {
            if ci > 0 { print!(","); }
            match d {
                DeepChannelData::Uint(v) => print!("[{}]", v.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(",")),
                DeepChannelData::Float(v) => print!("[{}]", v.iter().map(|x| format!("{x:.7}")).collect::<Vec<_>>().join(",")),
            }
        }
        print!("]}}");
    }
    println!("]");
}
