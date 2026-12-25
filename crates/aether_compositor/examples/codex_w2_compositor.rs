use aether_compositor::{BlenderColorOp as Op,Over,ImageBuffer,CompositorNodeTree as Tree,CompNodeKind as K};
use std::collections::BTreeMap;
fn main()->Result<(),String>{
    let bg=ImageBuffer{width:4,height:4,pixels:vec![[0.125,0.25,0.375,1.0],[0.5,0.75,1.5,0.75],[0.0625,0.125,0.0,0.25],[0.0,0.0,0.0,0.0],[0.25,0.5,0.75,1.0],[1.5,2.0,-0.125,0.5],[0.125,0.25,0.375,0.5],[0.5,0.5,0.5,1.0],[0.125,0.25,0.375,0.25],[0.5,0.75,1.5,0.75],[0.0625,0.125,0.0,0.125],[0.125,0.03,0.01,0.0],[0.375,0.75,0.2,1.0],[0.75,0.125,0.25,0.5],[0.125,0.125,0.0625,0.5],[0.5,0.625,0.375,1.0]]};
    let fg=ImageBuffer{width:4,height:4,pixels:vec![[1.0,0.5,0.25,0.25],[0.25,0.25,0.125,0.125],[0.25,0.125,0.125,0.75],[0.0,0.5,1.0,0.5],[0.125,0.25,0.5,1.0],[0.5,1.5,0.125,0.75],[0.125,0.25,0.125,0.25],[0.25,0.25,0.25,0.5],[0.375,0.125,0.25,0.5],[0.5,0.25,0.125,0.25],[0.5,0.25,0.125,0.125],[0.0,0.0,0.0,0.0],[0.5,0.125,0.375,0.25],[0.25,0.125,0.375,0.75],[0.125,0.125,0.125,0.5],[0.625,0.5,0.25,1.0]]};
    let cases=[
        ("exposure",Op::Exposure{stops:1.5}),
        ("bright_positive",Op::BrightContrast{brightness:12.5,contrast:37.}),
        ("bright_negative",Op::BrightContrast{brightness:-25.,contrast:-62.}),
        ("invert_color",Op::Invert{factor:0.625,color:true,alpha:false}),
        ("invert_alpha",Op::Invert{factor:0.375,color:false,alpha:true}),
        ("alpha_replace",Op::SetAlpha{alpha:0.625,replace:true}),
        ("alpha_apply",Op::SetAlpha{alpha:0.375,replace:false}),
        ("premultiply",Op::AlphaConvert{premultiply:true}),
        ("unpremultiply",Op::AlphaConvert{premultiply:false}),
        ("over_straight",Op::AlphaOver{factor:0.625,straight_alpha:true,mode:Over::Over}),
        ("over_associated",Op::AlphaOver{factor:0.75,straight_alpha:false,mode:Over::Over}),
        ("over_disjoint",Op::AlphaOver{factor:1.,straight_alpha:false,mode:Over::Disjoint}),
        ("over_conjoint",Op::AlphaOver{factor:1.,straight_alpha:false,mode:Over::Conjoint}),
    ];
    let mut rows=Vec::new();
    for(label,operation)in cases{
        let mut tree=Tree::new(label);
        let binary=matches!(operation,Op::AlphaOver{..});
        tree.add_node("bg",K::ImageInput{name:"bg".into()});
        tree.add_node("op",K::BlenderColor{operation});
        tree.link("bg","op",if binary{"Background"}else{"Image"});
        if binary{
            tree.add_node("fg",K::ImageInput{name:"fg".into()});tree.link("fg","op","Foreground");
        }
        tree.add_node("out",K::CompositeOutput);tree.link("op","out","Image");
        let p=tree.evaluate(&BTreeMap::from([("bg".into(),bg.clone()),("fg".into(),fg.clone())]))?.ok_or("missing output")?;
        rows.push(format!("\"{}\":{:?}",label,p.pixels));
    }
    println!("{{{}}}",rows.join(","));Ok(())
}
