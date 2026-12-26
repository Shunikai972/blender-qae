#![forbid(unsafe_code)]
use aether_geometry::{Mesh, AttributeValues as A};
use aether_nodes::{eval_blender_node,evaluate_spline,CatalogValue as V};
use aether_math::Vec3;
use serde_json::{json,Value};
use std::collections::BTreeMap;

fn view(m:&Mesh, control:&Mesh, length:f64)->Value {
    let n=m.vertices.len();
    let mut attrs=json!({});
    if n>0 {
        let attr=|ty:&str,values:Value|json!({"domain":"POINT","data_type":ty,"values":values});
        let cyclic=control.edges.last().is_some_and(|e|e[1]==0);
        let mut res=0;
        for a in &control.custom_attributes {
            match (&*a.name,&a.values) {
                ("resolution",A::Int(v))=>res=v[0],
                ("handle_left"|"handle_right",A::Vec3(v))=>{
                    let values:Vec<_>=(0..n).map(|i|{
                        let t=i as f32/(n-1) as f32;
                        [0,1,2].map(|k|v[0][k]*(1.-t)+v[1][k]*t)
                    }).collect();
                    attrs[a.name.replace("handle_","check_")]=attr("FLOAT_VECTOR",json!(values));
                },
                _=>{}
            }
        }
        attrs["check_resolution"]=attr("INT",json!(vec![res;n]));
        attrs["check_count"]=attr("INT",json!(vec![control.vertices.len();n]));
        attrs["check_cyclic"]=attr("BOOLEAN",json!(vec![cyclic;n]));
        attrs["check_length"]=attr("FLOAT",json!(vec![length;n]));
    }
    json!({"verts":m.vertices,"edges":m.edges,"faces":m.faces,"attributes":attrs})
}
fn main(){
    let cases:Vec<Value>=serde_json::from_reader(std::io::stdin()).unwrap();
    let mut out=json!({});
    for c in cases {
        let id=c["node"].as_str().unwrap();
        let mut p:BTreeMap<String,V>=serde_json::from_value(c["sockets"].clone()).unwrap();
        let mode=c["properties"]["mode"].as_str().unwrap_or("");
        p.insert("Mode".into(),V::Text(mode.into()));
        let V::Geometry(m)=eval_blender_node(id,&p).unwrap() else{panic!("invalid curve {c}")};
        let line=evaluate_spline(&m).unwrap();
        let length:f64=line.edges.iter().map(|e|{
            let [a,b]=e.map(|i|Vec3::from_array(line.vertices[i as usize]));
            (b-a).length()
        }).sum();
        let mut scalars=json!({});
        if mode=="POINTS" && (id.ends_with("Circle")||id.ends_with("Arc")){
            for key in ["Center","Normal","Radius"]{
                p.insert("Output".into(),V::Text(key.into()));
                scalars[format!("check_{}",key.to_lowercase())]=match eval_blender_node(id,&p).unwrap(){
                    V::Vec3(v)=>json!(v),V::Float(v)=>json!(v),other=>panic!("{other:?}")
                };
                if id.ends_with("Circle"){break}
            }
        }
        out[c["name"].as_str().unwrap()]=json!({"control":view(&m,&m,length),"evaluated":view(&line,&m,length),"scalars":scalars});
    }
    println!("{out}");
}
