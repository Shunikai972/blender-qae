use aether_compositor::{ImageBuffer,codex_context::{keying,KeySettings}};

fn main() {
    let img=ImageBuffer::solid(8,8,[0.2,0.5,0.1,1.0]);
    let key=ImageBuffer::solid(8,8,[0.1,0.9,0.1,1.0]);
    let mut cases=Vec::new();
    for (lo,hi) in [(0.0,1.0),(-0.5,1.5),(-0.5,0.9),(0.2,1.5)] {
        let s=KeySettings{levels:[lo,hi],edge_radius:0,tolerance:0.1,..Default::default()};
        let result=keying(&img,&key,None,None,&s).unwrap();
        assert_eq!(result.matte.pixels.len(),64);
        let reds:Vec<f32>=result.matte.pixels.iter().map(|p|p[0]).collect();
        cases.push(format!("{{\"levels\":[{},{}],\"reds\":{:?}}}",lo,hi,reds));
    }
    println!("[{}]",cases.join(","));
}
