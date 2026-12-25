#![forbid(unsafe_code)]
use aether_geometry::{Face,Mesh,QuadOptions,UvLayer,VertexGroup};
use aether_geometry::quad_remesh::{quad_remesh_advanced,QuadTarget,cross_field};
use serde::Deserialize;use serde_json::json;
#[derive(Deserialize)]struct Case{
    p:Vec<[f64;3]>,f:Vec<Vec<u32>>,target:usize,
    #[serde(default)]sym:[bool;3], #[serde(default)]uv_layers:Vec<UvLayer>,#[serde(default)]vertex_groups:Vec<VertexGroup>,
    #[serde(default)]ratio:Option<f64>,#[serde(default)]length:Option<f64>,
}
fn main()->Result<(),Box<dyn std::error::Error>>{
    let cases:std::collections::BTreeMap<String,Case>=serde_json::from_slice(&std::fs::read(std::env::args().nth(1).ok_or("input JSON required")?)?)?;
    let mut out=json!({});
    for(k,c)in cases{let mut m=Mesh::new(&k,c.p,c.f.into_iter().map(|vertices|Face{vertices,material_index:0,smooth:true}).collect());
        m.uv_layers=c.uv_layers;m.vertex_groups=c.vertex_groups;
        let t=c.ratio.map(QuadTarget::Ratio).or(c.length.map(QuadTarget::EdgeLength)).unwrap_or(QuadTarget::Faces(c.target));
        let now=std::time::Instant::now();
        out[k]=match quad_remesh_advanced(&m,QuadOptions::default(),t,c.sym){
            Ok(m)=>{let elapsed=now.elapsed().as_secs_f64();let field=cross_field(&m,8);
                json!({"p":m.vertices,"f":m.faces.iter().map(|f|&f.vertices).collect::<Vec<_>>(),"seconds":elapsed,"singularities":field.as_ref().map(|f|f.singular_vertices.len()).ok(),"post_validation_error":field.as_ref().err().map(|e|e.to_string()),"uv_layers":m.uv_layers,"vertex_groups":m.vertex_groups})},
            Err(e)=>json!({"error":e.to_string(),"seconds":now.elapsed().as_secs_f64()})
        };
    }println!("{}",serde_json::to_string(&out)?);Ok(())
}