use aether_io::alembic_seq::inspect_ogawa;
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let path = std::env::args().nth(1).ok_or("usage: wave259_abc_instances <file.abc>")?;
    let bytes = fs::read(path)?;
    let idx = inspect_ogawa(&bytes)?;
    let resolved = idx.resolved_instances()?;
    let inst_items: Vec<String> = resolved
        .iter()
        .map(|(inst, proto)| format!("[\"{inst}\",\"{proto}\"]"))
        .collect();
    let objs: Vec<String> = idx
        .objects
        .iter()
        .filter(|o| o.is_instance)
        .map(|o| format!("\"{}\"", o.path))
        .collect();
    println!(
        "{{\"object_count\":{},\"instance_count\":{},\"instances\":[{}],\"resolved\":[{}]}}",
        idx.objects.len(),
        objs.len(),
        objs.join(","),
        inst_items.join(",")
    );
    Ok(())
}
