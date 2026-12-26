#![forbid(unsafe_code)]
use aether_compositor::{ImageBuffer,codex_context::{KeySettings,key_post::{keying_with_postprocess,PostSettings}}};
use std::io::{self, Read, Write};
fn main() -> Result<(),Box<dyn std::error::Error>> {
    let mut source=String::new();io::stdin().read_to_string(&mut source)?;
    let v=source.split_whitespace().map(str::parse::<f32>).collect::<Result<Vec<_>,_>>()?;
    if v.len()!=16*16*4{return Err("Expected exactly 16x16 RGBA".into());}
    let img=ImageBuffer{width:16,height:16,pixels:v.chunks_exact(4).map(|p|[p[0],p[1],p[2],p[3]]).collect()};
    let key=ImageBuffer::solid(16,16,[0.125,0.875,0.125,1.0]);
    let garbage=ImageBuffer::solid(16,16,[0.0625;4]);
    let core=ImageBuffer::solid(16,16,[0.125;4]);
    let mut output=io::BufWriter::new(io::stdout().lock());
    for (i,(blur_size,dilate_size)) in [(0,0),(1,0),(2,0),(5,0),(0,1),(0,-2),(4,2),(3,-1)].into_iter().enumerate(){
        let r=keying_with_postprocess(&img,&key,Some(&garbage),Some(&core),&KeySettings::default(),PostSettings{blur_size,dilate_size})?;
        for (name,buf) in [("Image",r.image),("Matte",r.matte),("Edges",r.edges)] {
            write!(output,"{i}_{name}")?;
            for px in buf.pixels{for c in px{write!(output," {c}")?;}}
            writeln!(output)?;
        }
    }
    Ok(())
}
