use aether_io::usdc_composition::scalar::{resolve_scalar_defaults,ScalarValue};
use serde_json::{json,Value};
use std::path::{Path,Component};
fn encode(v:&ScalarValue)->Value{match v{
    ScalarValue::Bool(x)=>json!(x),ScalarValue::Int(x)=>json!(x),ScalarValue::UInt(x)=>json!(x),
    ScalarValue::Real(x) if x.is_finite()=>json!(x),ScalarValue::Real(x)=>json!({"nonfinite":x.to_string()}),
    ScalarValue::Text(x)=>json!(x),ScalarValue::Vector(x) if x.iter().all(|v|v.is_finite())=>json!(x),
    ScalarValue::Vector(_)=>json!({"unsupported_nonfinite_vector":true}),
    ScalarValue::Blocked=>Value::Null,ScalarValue::Unsupported(kind)=>json!({"unsupported_type":kind}),
}}
fn main(){
 let args:Vec<_>=std::env::args().skip(1).collect();let p=Path::new(&args[0]);let dir=p.parent().unwrap();
 let missing=args.get(1).map(String::as_str);
 let resolver=|name:&str|{
    let a=Path::new(name);
    if missing==Some(name)||a.components().count()!=1||!matches!(a.components().next(),Some(Component::Normal(_))){return None;}
    std::fs::read(dir.join(a)).ok()
 };
 let r=resolve_scalar_defaults(&std::fs::read(p).unwrap(),&resolver,8).unwrap();
 let values=r.defaults.iter().map(|(p,v)|(p.clone(),encode(&v.value))).collect::<serde_json::Map<String,Value>>();
 println!("{}",json!({"defaults":values,"unresolved_assets":r.unresolved_assets,"unsupported_arcs":r.unsupported_arcs}));
}
