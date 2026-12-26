#![forbid(unsafe_code)]
use aether_compositor::{CompNodeKind,CompositorNodeTree, ImageBuffer, codex_linear_space::LinearSpace::*};
use std::collections::BTreeMap;
use std::io::{self, Read, Write};
fn main() -> Result<(),Box<dyn std::error::Error>> {
    let mut buffer=String::new();
    io::stdin().read_to_string(&mut buffer)?;
    let v=buffer.split_whitespace().map(str::parse::<f32>).collect::<Result<Vec<_>,_>>()?;
    if v.len()!=16*16*4 { return Err("Expected exactly 16x16 RGBA".into()); }
    let pixels=v.chunks_exact(4).map(|p|[p[0],p[1],p[2],p[3]]).collect();
    let inputs=BTreeMap::from([("source".into(),ImageBuffer{width:16,height:16,pixels})]);
    let mut out=io::BufWriter::new(io::stdout().lock());
    let spaces=[Rec709,P3D65,Rec2020,XyzD65,AcesAp0,AcesCg];
    for (f,&from) in spaces.iter().enumerate(){ for (t,&to) in spaces.iter().enumerate(){
        let mut tree=CompositorNodeTree::new("Named linear space");
        tree.add_node("src",CompNodeKind::ImageInput{name:"source".into()});
        tree.add_node("matrix",CompNodeKind::ConvertLinearSpace{from,to});
        tree.add_node("out",CompNodeKind::CompositeOutput);
        tree.link("src","matrix","Image"); tree.link("matrix","out","Image");
        let img=tree.evaluate(&inputs)?.ok_or("Missing graph output")?;
        write!(out,"{f} {t}")?;
        for p in &img.pixels {for &c in p {write!(out," {c}")?;}}
        writeln!(out)?;
    }}
    Ok(())
}