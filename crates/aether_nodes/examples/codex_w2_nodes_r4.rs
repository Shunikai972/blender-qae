#![forbid(unsafe_code)]
use aether_nodes::{eval_blender_node,CatalogValue as V};
use serde::Deserialize;
use serde_json::{json,Value};
use std::collections::BTreeMap;
#[derive(Deserialize)]
struct Case{name:String,node:String,native:BTreeMap<String,V>}
#[derive(Deserialize)]
struct ListCase{name:String,text:Option<String>,separator:Option<String>,op:Option<String>,#[serde(default)]params:BTreeMap<String,V>}
fn json_val(v:V)->Value{
    match v{
        V::Float(v)=>json!(v),V::Bool(v)=>json!(v),V::Text(s)=>json!(s),V::Int(v)=>json!(v),V::Vec3(v)=>json!(v),V::Quat(v)=>json!(v),V::Color(v)=>json!(v),V::Matrix4(v)=>json!(v),
        V::List{values,..}=>json!(values.into_iter().map(json_val).collect::<Vec<_>>()),
        V::InvalidInput(s)=>json!({"invalid":s}),_=>json!({"unexpected_type":true})
    }
}
fn run_list(c:ListCase)->Result<Value,Box<dyn std::error::Error>>{
    let mut list=if let Some(s)=c.text{
        eval_blender_node("FunctionNodeSplitString",&BTreeMap::from([("String".into(),V::Text(s)),("Separator".into(),V::Text(c.separator.unwrap_or_default()))])).ok_or("split not run")?
    }else{
        eval_blender_node("GeometryNodeFieldToList",&c.params).ok_or("field-to-list not run")?
    };
    if let Some(op)=c.op{
        let mut p=c.params;p.insert("List".into(),list);
        list=eval_blender_node(&op,&p).ok_or("list operation not run")?;
    }
    let count=eval_blender_node("GeometryNodeListLength",&BTreeMap::from([("List".into(),list.clone())])).ok_or("list length not run")?;
    let V::Int(n)=count else{return Ok(json_val(count))};
    let mut values=Vec::new();
    for i in 0..n{
        let p=BTreeMap::from([("List".into(),list.clone()),("Index".into(),V::Int(i))]);
        values.push(json_val(eval_blender_node("GeometryNodeListGetItem",&p).ok_or("list get item not run")?));
    }
    let V::List{element,..}=list else{return Ok(json_val(list))};
    Ok(json!({"length":n,"values":values,"element":element}))
}
fn main()->Result<(),Box<dyn std::error::Error>>{
    let mode=std::env::args().nth(1).unwrap_or_default();
    let mut out=BTreeMap::<String,Value>::new();
    if mode=="lists"{
        let cases:Vec<ListCase>=serde_json::from_reader(std::io::stdin().lock())?;
        for c in cases{let name=c.name.clone();out.insert(name,run_list(c)?);}
    }else{
        let cases:Vec<Case>=serde_json::from_reader(std::io::stdin().lock())?;
        for c in cases{let v=eval_blender_node(&c.node,&c.native).ok_or("node not routed")?;out.insert(c.name,json_val(v));}
    }
    println!("{}",serde_json::to_string(&out)?);Ok(())
}
