use aether_dna::BlendFile;
use std::env;
use std::path::Path;

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

fn main() {
    let path = env::args().nth(1).expect("usage: wave146_override <override.blend>");
    let bf = BlendFile::open(Path::new(&path)).expect("open blend");
    let libs = bf.extract_libraries();
    let ovs = bf.extract_library_overrides();
    let objs = bf.extract_objects();
    print!("{{\"libraries\":[");
    for (i, l) in libs.iter().enumerate() {
        if i > 0 { print!(","); }
        print!("{{\"name\":\"{}\",\"filepath\":\"{}\"}}", esc(&l.name), esc(&l.filepath));
    }
    print!("],\"overrides\":[");
    for (i, o) in ovs.iter().enumerate() {
        if i > 0 { print!(","); }
        print!("{{\"id_code\":\"{}\",\"id_name\":\"{}\",\"ref\":{},\"props\":{}}}",
               esc(&o.id_code), esc(&o.id_name), o.reference_ptr, o.property_links_present);
    }
    print!("],\"objects\":[");
    for (i, o) in objs.iter().enumerate() {
        if i > 0 { print!(","); }
        let l = o.transform.location;
        print!("{{\"name\":\"{}\",\"location\":[{:.7},{:.7},{:.7}]}}", esc(&o.name), l[0], l[1], l[2]);
    }
    println!("]}}");
}
