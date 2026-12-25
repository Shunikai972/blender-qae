#![forbid(unsafe_code)]
use aether_compositor::{BlenderColorOp as Op,Over,ImageBuffer,CompositorNodeTree as Tree,CompNodeKind as K};
use std::collections::BTreeMap;
#[test]
fn premultiplication_roundtrip_and_zero_alpha_rules(){
    let src=ImageBuffer{width:2,height:1,pixels:vec![[1.,0.5,-0.25,0.25],[0.2,0.3,0.4,0.]]};
    let p=Op::AlphaConvert{premultiply:true}.apply(&src,None).unwrap();
    let u=Op::AlphaConvert{premultiply:false}.apply(&p,None).unwrap();
    assert_eq!(u.pixels[0],src.pixels[0]);assert_eq!(u.pixels[1],[0.;4]);
    let u=Op::AlphaConvert{premultiply:false}.apply(&src,None).unwrap();
    assert_eq!(u.pixels[1],src.pixels[1]);
}
#[test]
fn rejects_malformed_image_and_canvas_mismatch(){
    let a=ImageBuffer::solid(2,2,[0.;4]);
    let bad=ImageBuffer{width:2,height:3,pixels:vec![[0.;4]]};
    let over=Op::AlphaOver{factor:1.,straight_alpha:false,mode:Over::Over};
    assert!(over.apply(&a,Some(&bad)).is_err());
    assert!(over.apply(&a,Some(&ImageBuffer::solid(2,1,[0.;4]))).is_err());
    assert!(over.apply(&a,None).is_err());
}
#[test]
fn compositor_graph_rejects_duplicate_socket_and_bad_input(){
    let mut t=Tree::new("malformed");t.add_node("a",K::SolidColor{width:2,height:2,rgba:[1.;4]});t.add_node("b",K::SolidColor{width:2,height:2,rgba:[0.;4]});t.add_node("out",K::CompositeOutput);t.link("a","out","Image");t.link("b","out","Image");
    assert!(t.evaluate(&BTreeMap::new()).is_err());
    let mut t=Tree::new("oversized");t.add_node("a",K::SolidColor{width:u32::MAX,height:2,rgba:[1.;4]});t.add_node("out",K::CompositeOutput);t.link("a","out","Image");assert!(t.evaluate(&BTreeMap::new()).is_err());
}
