//! Differential runner: real operator.execute plus explicitly labelled old kernel controls.
use aether_geometry::{Face, Mesh, ShapeKey, UvLayer, VertexGroup};
use aether_mcp::AetherEngine;
use serde::Deserialize;
use serde_json::{json,Value};
use std::io::{self, Read};

#[derive(Deserialize)]
struct Fixture {
    name:String, op:String, params:Value, vertices:Vec<[f64;3]>, faces:Vec<Vec<u32>>,
    uvs:Vec<UvLayer>, groups:Vec<VertexGroup>, selected:Vec<u32>, #[serde(default)] shape_keys:Vec<ShapeKey>, #[serde(default)] locked:Vec<usize>,
}
fn snap(engine:&AetherEngine)->Value{
    let ob=engine.scene.find_by_name("Fixture").unwrap();
    let m=&ob.source_mesh;
    let weights:Vec<_>=m.vertex_groups.iter().map(|g|{
        let mut ws=vec![None;m.vertices.len()];
        for &(i,w) in &g.weights{ws[i as usize]=Some(w);}
        json!([g.name,ws])
    }).collect();
    json!({"vertices":m.vertices,"faces":m.faces.iter().map(|f| &f.vertices).collect::<Vec<_>>(),
        "uvs":m.uv_layers,"groups":weights,"shape_keys":m.shape_keys})
}
fn run(engine:&mut AetherEngine,f:&Fixture,legacy:bool)->Value{
    let mut m=Mesh::new("Fixture",f.vertices.clone(),f.faces.iter().map(|v|Face{vertices:v.clone(),material_index:0,smooth:false}).collect());
    m.uv_layers=f.uvs.clone();m.vertex_groups=f.groups.clone();m.shape_keys=f.shape_keys.clone();
    if let Some(obj)=engine.scene.find_by_name_mut("Fixture"){obj.source_mesh=m;}else{engine.scene.add_object("Fixture",m,Default::default());}
    engine.w142.locked_vgroups=f.locked.iter().map(|&i|("Fixture".into(),i)).collect();
    let mut sel=aether_geometry::MeshSelection::default();sel.faces=f.selected.iter().copied().collect();
    engine.scene.set_selection("Fixture",sel).unwrap();
    let initial=snap(engine);
    let now=std::time::Instant::now();
    let result=if legacy && aether_mcp::ops_wave142::supports_operator(&f.op){
        aether_mcp::ops_wave142::execute(engine,&f.op,&f.params)
    }else if legacy{
        aether_mcp::ops_wave56::execute_wave56(engine,&f.op,&f.params)
        .or_else(||aether_mcp::ops_wave59::execute_wave59(engine,&f.op,&f.params)).unwrap()
    }else{
        let request=json!({"jsonrpc":"2.0","id":9,"method":"tools/call",
            "params":{"name":"operator.execute","arguments":{"idname":f.op,"params":f.params}}});
        let response=engine.handle_jsonrpc(&request).expect("tools/call returns a response");
        assert_eq!(response["id"],9);
        let result=&response["result"];
        match result["isError"].as_bool().expect("MCP envelope"){
            false=>Ok(result["structuredContent"].clone()),
            true=>Err(aether_core::AetherError::InvalidInput(result["content"][0]["text"].as_str().unwrap().into()))
        }
    };
    json!({"name":f.name,"ok":result.is_ok(),"error":result.as_ref().err().map(|e|e.to_string()),
        "response":result.ok(),"elapsed_ms":now.elapsed().as_secs_f64()*1000.,"initial":initial,"state":snap(engine)})
}
fn main(){
    if std::env::args().nth(1).as_deref()==Some("--mcp-stdio"){
        AetherEngine::new(std::env::current_dir().unwrap()).serve_stdio().unwrap();
        return;
    }
    let mut src=String::new();io::stdin().read_to_string(&mut src).unwrap();
    let req:Value=serde_json::from_str(&src).unwrap();
    let mut engine=AetherEngine::new(std::env::current_dir().unwrap());
    if let Some(ids)=req["catalog"].as_array(){
        let catalog:Vec<_>=ids.iter().map(|id|{
            match engine.call_tool("operator.describe",&json!({"idname":id})){
                Ok(r)=>json!([id,r["routed"],r["rust_native_available"],r["status"]]),
                Err(e)=>json!([id,false,false,e.to_string()])
            }
        }).collect();
        // One known, fixed in-memory audit control, not arbitrary catalogue execution.
        let brush_before=serde_json::to_value(&engine.w139).unwrap();
        let reply=engine.handle_jsonrpc(&json!({"jsonrpc":"2.0","id":11,"method":"tools/call",
            "params":{"name":"operator.execute","arguments":{"idname":"brush.asset_revert","params":{}}}})).unwrap();
        let unchanged=brush_before==serde_json::to_value(&engine.w139).unwrap();
        println!("{}",json!({"catalog":catalog,"fresh_engine_brush_revert":{"rpc":reply,"brush_state_unchanged":unchanged}}));return
    }
    let fixtures:Vec<Fixture>=serde_json::from_value(req["fixtures"].clone()).unwrap();
    let mut out=Vec::new();
    for f in &fixtures{out.push(json!({"native":run(&mut engine,f,false),"historical_kernel":run(&mut engine,f,true)}));}
    println!("{}",json!({"cases":out}));
}
