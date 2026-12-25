use aether_core::assets::{AssetFilter,AssetCatalog,AssetEntry};
use serde::Deserialize;
use serde_json::json;
use std::{io::Read,collections::BTreeSet};
#[derive(Deserialize)]
struct Request{assets:Vec<AssetEntry>,queries:Vec<AssetFilter>,known_paths:BTreeSet<String>}
fn main(){
    let mut s=String::new();std::io::stdin().read_to_string(&mut s).unwrap();
    let req:Request=serde_json::from_str(&s).unwrap();
    let mut cat=AssetCatalog::default();for a in req.assets{cat.register(a);}
    let result:Vec<_>=req.queries.iter().map(|f|json!({
        "assets":cat.filter(f).iter().map(|a|&a.id).collect::<Vec<_>>(),
        "gallery":cat.gallery_index(f,&req.known_paths)
    })).collect();
    println!("{}",serde_json::to_string(&result).unwrap());
}
