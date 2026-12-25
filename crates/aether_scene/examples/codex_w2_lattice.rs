use aether_scene::lattice::Lattice;
use aether_math::Mat4;
use serde::Deserialize;
use std::io::Read;
#[derive(Deserialize)]
struct Case{
    id:String,lattice:Lattice,coords:Vec<[f64;3]>,object_world:Mat4,lattice_world:Mat4,
    strength:f64,weights:Option<Vec<f64>>,invert:bool,
}
fn main(){
    let mut input=String::new();std::io::stdin().read_to_string(&mut input).unwrap();
    let cases:Vec<Case>=serde_json::from_str(&input).unwrap();
    let out:std::collections::BTreeMap<_,_>=cases.into_iter().map(|c|{
        (c.id,c.lattice.deform(&c.coords,c.object_world,c.lattice_world,c.strength,c.weights.as_deref(),c.invert).unwrap())
    }).collect();
    println!("{}",serde_json::to_string(&out).unwrap());
}
