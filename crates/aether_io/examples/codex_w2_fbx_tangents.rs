use aether_geometry::Mesh;
use aether_io::{fbx_binary::export_animated_fbx_binary,fbx_import::clips::{read_detailed,TICKS_PER_SECOND}};
use serde_json::json;
use std::path::Path;
fn main(){
 let args:Vec<_>=std::env::args().skip(1).collect();let p=Path::new(&args[1]);
 if args[0]=="make" {
    let m=Mesh::create_box("Cube",[1.,1.,1.]);
    let keys=[(1.,[0.2,-1.,0.4]),(5.,[1.9,0.3,-0.5]),(11.,[-0.7,2.4,1.3]),(19.,[1.2,0.8,-1.7])];
    std::fs::write(p,export_animated_fbx_binary("CurveMesh",&m,24.,&keys)).unwrap();return;
 }
 let b=std::fs::read(p).unwrap();
 if args[0]=="check"{println!("{}",json!({"error":read_detailed(&b).err().map(|x|x.to_string())}));return;}
 let clips=read_detailed(&b).unwrap();
 let clip=clips.values().next().unwrap();let layer=clip.layers.values().next().unwrap();
 let frames=[1.,1.25,2.5,4.,5.,6.25,8.,10.5,11.,12.5,15.,18.5,19.];
 let mut src=vec![];let mut lin=vec![];let mut handles=vec![];
 for axis in ["d|X","d|Y","d|Z"]{
    let c=layer.curves.iter().find(|c|c.curve.property=="Lcl Translation"&&c.curve.component==axis).unwrap();
    let ticks=frames.map(|f|((f-1.)/24.*TICKS_PER_SECOND as f64).round() as i64);
    src.push(ticks.map(|t|c.sample_source(t).unwrap()));
    lin.push(ticks.map(|t|c.sample_linear_projection(t).unwrap()));
    handles.push(c.source_tangents().unwrap().iter().map(|t|[t.left,t.right]).collect::<Vec<_>>());
 }
 println!("{}",json!({"source":src,"linear":lin,"handles":handles}));
}
