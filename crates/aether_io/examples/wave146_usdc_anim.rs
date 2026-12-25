use aether_io::import_usdc_multi_prim_animation;
use std::env;
use std::fs;

fn main() {
    let path = env::args().nth(1).expect("usage: wave146_usdc_anim <file.usdc>");
    let bytes = fs::read(&path).expect("read usdc");
    let anim = import_usdc_multi_prim_animation(&bytes).expect("decode usdc anim");
    print!("{{\"tracks\":[");
    for (ti, t) in anim.tracks.iter().enumerate() {
        if ti > 0 { print!(","); }
        print!("{{\"prim_path\":\"{}\",\"property\":\"{}\",\"samples\":[", t.prim_path, t.property);
        for (si, (f, v)) in t.samples.iter().enumerate() {
            if si > 0 { print!(","); }
            print!("[{f:.7},[{:.7},{:.7},{:.7}]]", v[0], v[1], v[2]);
        }
        print!("]}}");
    }
    println!("]}}");
}
