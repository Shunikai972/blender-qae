use aether_io::usdc_composition::import_usdc_composition;
use std::env;
use std::fs;

fn main() {
    let path = env::args().nth(1).expect("usage: wave150_usdc_dict <file.usdc>");
    let bytes = fs::read(&path).expect("read usdc");
    let comp = import_usdc_composition(&bytes).expect("decode usdc comp");
    println!("{:?}", comp.decoded_dicts);
}
