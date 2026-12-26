#![forbid(unsafe_code)]
use aether_core::Certainty;
use aether_volumes::SparseSdfGrid;
use std::collections::BTreeMap;

fn main() {
    // All coordinates and particle radii are expressed in voxel units.
    let frames=[([1,1,1],0.25),([1,1,0],0.25),([3,1,1],2.125)];
    for (second,radius) in frames {
        let vs=0.125;
        let mut g=SparseSdfGrid{voxel_size:vs,origin:[-5.*vs;3],dims:[16;3],values:BTreeMap::new(),sign_certainty:Certainty::Exact};
        for x in 0..16 { for y in 0..16 { for z in 0..16 {
            let at=[x,y,z].map(|i|i as f64 - 5.);
            let scalar=[[0,0,0],second].iter().map(|pos| {
                let r2:f64=at.iter().zip(pos).map(|(x,p)|(x-f64::from(*p)).powi(2)).sum();
                r2.sqrt()-radius
            }).fold(f64::INFINITY,f64::min).clamp(-1.,1.);
            g.values.insert((x,y,z),scalar as f32);
        }}}
        let m=g.extract_surface_nets("surface",0.);
        let faces:Vec<_>=m.faces.iter().map(|f|&f.vertices).collect();
        println!("{{\"verts\":{:?},\"faces\":{:?}}}",m.vertices,faces);
    }
}
