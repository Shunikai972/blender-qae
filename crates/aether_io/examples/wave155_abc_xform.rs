use aether_io::import_alembic_ogawa_xforms;
use std::env;
use std::fs;

fn main() {
    let path = env::args().nth(1).expect("usage: wave155_abc_xform <file.abc>");
    let data = fs::read(&path).expect("read abc");
    let tracks = import_alembic_ogawa_xforms(&data).expect("parse abc xforms");
    let trans: Vec<Vec<[f64; 3]>> = tracks.iter().map(|t| t.translations.clone()).collect();
    println!("{{\"tracks\":{},\"translations\":{:?}}}", tracks.len(), trans);
}
