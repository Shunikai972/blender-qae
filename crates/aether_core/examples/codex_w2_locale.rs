use aether_core::{MoCatalog,plural::PluralRule};
use serde_json::{json,Map};
fn main(){
    let mut result=Map::new();
    for arg in std::env::args().skip(1){
        let data=std::fs::read(&arg).unwrap();
        let cat=MoCatalog::parse(&data).unwrap();
        let rule=PluralRule::from_header(cat.messages.get("").map(String::as_str).unwrap_or_default()).unwrap();
        let lang=std::path::Path::new(&arg).ancestors().nth(2).unwrap().file_name().unwrap().to_string_lossy().to_string();
        let counts=[0u64,1,2,3,4,5,10,11,12,20,21,22,25,99,100,101,102,1001,1000000];
        let messages=["Object Mode","Edit Mode","Mesh","Modifier","Render","Object","Material","No matching message x_99"];
        result.insert(lang,json!({"indices":counts.map(|n|rule.index(n).unwrap()),"lookup":messages.map(|m|cat.translate(m)),"singular_plural":counts.map(|n|cat.translate_plural(None,"apple","apples",n).unwrap()),"context_plural":counts.map(|n|cat.translate_plural(Some("fruit"),"apple","apples",n).unwrap())}));
    }
    println!("{}",serde_json::Value::Object(result));
}
