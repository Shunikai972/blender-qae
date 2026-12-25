#![forbid(unsafe_code)]
use aether_mcp::AetherEngine;
use serde_json::{json, Value};

fn main() {
    let args: Vec<Value> = serde_json::from_str(&std::env::args().nth(1).unwrap()).unwrap();
    let mut engine = AetherEngine::new(".");
    let states: Vec<Value> = args
        .iter()
        .map(|op| {
            let v = engine
                .call_tool("operator.execute", &json!({"idname":op[0],"params":op[1]}))
                .unwrap();
            v["text"].clone()
        })
        .collect();
    println!("{}", json!(states));
}
