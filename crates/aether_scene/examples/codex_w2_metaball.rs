use aether_scene::metaball::{MetaElement,MetaField};
use aether_geometry::TopologyGraph;
use serde::Deserialize;
use serde_json::json;
use std::io::Read;
#[derive(Deserialize)]
struct Case{id:String,elements:Vec<MetaElement>,threshold:f64,resolution:f64,vertices:Vec<[f64;3]>}
fn main(){
    let mut input=String::new();std::io::stdin().read_to_string(&mut input).unwrap();
    let cases:Vec<Case>=serde_json::from_str(&input).unwrap();
    let out:std::collections::BTreeMap<_,_>=cases.into_iter().map(|c|{
        let field=MetaField::new(&c.elements,c.threshold).unwrap();
        let m=field.surface(c.resolution).unwrap();
        let b=m.bounds();
        let residual=|verts:&[[f64;3]]|verts.iter().map(|&v|(field.density(v).unwrap()-c.threshold).abs()).fold(0.,f64::max);
        let topo=TopologyGraph::from_mesh(&m);
        (c.id,json!({"bounds":[b.min.to_array(),b.max.to_array()],"volume":m.signed_volume().abs(),"blender_density_residual":residual(&c.vertices),"native_density_residual":residual(&m.vertices),"watertight":topo.is_watertight_manifold(),"vertices":m.vertices.len(),"faces":m.faces.len()}))
    }).collect();
    println!("{}",serde_json::to_string(&out).unwrap());
}
