use aether_io::usdc_composition::import_usdc_composition;
fn main() {
    let b = std::fs::read(std::env::args_os().nth(1).unwrap()).unwrap();
    let c = import_usdc_composition(&b).unwrap();
    let r = &c.references[0];
    println!(
        "{}",
        serde_json::json!([
            c.selections[&("/Asset".into(), "shape".into())],
            c.prim_types["/Copy/Geom"],
            r.owner,
            r.target,
            r.operation,
            r.offset,
            r.scale
        ])
    );
}
