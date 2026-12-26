#![forbid(unsafe_code)]
use aether_nodes::{eval_blender_node,CatalogValue as V};
use serde_json::{json,Value};
use std::collections::BTreeMap;

fn main(){
    let cases:Vec<Value>=serde_json::from_reader(std::io::stdin()).unwrap();
    let mut out=json!({});
    for case in cases{
        let id="GeometryNodeMeshIcoSphere";
        let mut p:BTreeMap<String,V>=serde_json::from_value(case["sockets"].clone()).unwrap();
        let V::Geometry(m)=eval_blender_node(id,&p).unwrap() else{panic!("mesh rejected")};
        let mut uv=vec![];
        let mut domain=None;
        if case["uv"]==true{
            p.insert("Output".into(),V::Text("UV Map".into()));
            let V::List{values,..}=eval_blender_node(id,&p).unwrap() else{panic!("UV rejected")};
            for x in values{
                let V::Vec3(v)=x else{panic!("UV type")};
                uv.push(v);
            }
            p.insert("Output".into(),V::Text("UV Map Domain".into()));
            let V::Text(s)=eval_blender_node(id,&p).unwrap() else{panic!("domain")};
            domain=Some(s);
        }
        out[case["name"].as_str().unwrap()]=json!({
            "verts":m.vertices,"edges":m.edges,"face_normals":m.face_normals,
            "vertex_normals":m.vertex_normals,"uv_domain":domain,"uvs":uv,
            "faces":m.faces.iter().map(|f|&f.vertices).collect::<Vec<_>>(),
            "materials":m.faces.iter().map(|f|f.material_index).collect::<Vec<_>>(),
            "smooth":m.faces.iter().map(|f|f.smooth).collect::<Vec<_>>()
        });
    }
    println!("{out}");
}
