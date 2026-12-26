#![forbid(unsafe_code)]
//! Wave 265 differential runner for `aether_rigging::constraints::eval_driver_expr`
//! against real Blender 5.2.2 LTS `driver.expression` evaluation (`BLI_expr_pylike_eval`).
use aether_rigging::constraints::eval_driver_expr;
use std::collections::BTreeMap;
use std::io::Read;

fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            _ => out.push(c),
        }
    }
    out
}

fn main() {
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input).unwrap();
    print!("{{");
    let mut first = true;
    for line in input.lines() {
        if line.trim().is_empty() {
            continue;
        }
        let mut parts = line.split('\t');
        let name = parts.next().unwrap();
        let expr = parts.next().unwrap();
        let vars_s = parts.next().unwrap_or("");
        let mut vars = BTreeMap::new();
        for kv in vars_s.split(',').filter(|s| !s.is_empty()) {
            let (k, v) = kv.split_once('=').unwrap();
            vars.insert(k.to_string(), v.parse::<f64>().unwrap());
        }
        if !first {
            print!(",");
        }
        first = false;
        match eval_driver_expr(expr, &vars) {
            Ok(v) => print!("\"{}\":{{\"ok\":true,\"value\":{v}}}", json_escape(name)),
            Err(e) => print!(
                "\"{}\":{{\"ok\":false,\"error\":\"{}\"}}",
                json_escape(name),
                json_escape(&e.to_string())
            ),
        }
    }
    println!("}}");
}
