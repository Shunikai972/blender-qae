use aether_dna::writer::{
    export_ext141_blend, BlendCurveSpec, BlendMetaBallSpec, BlendMetaElemSpec, BlendWorldSpec,
};
use std::fs;

fn main() {
    let out_dir = std::env::args().nth(1).expect("out dir");
    let world = BlendWorldSpec { name: "AetherWorld", horizon_rgb: [0.15, 0.35, 0.75] };
    let pts = [[0.0f32, 0.0, 0.0], [1.0, 0.5, 0.25], [2.0, 0.0, 1.0]];
    let rads = [1.0f32, 0.5, 0.25];
    let curves = [BlendCurveSpec { name: "PathCurve", points: &pts, radii: &rads, cyclic: true, location: [0.0, 1.0, 2.0] }];
    let elems = [
        BlendMetaElemSpec { position: [0.0, 0.0, 0.0], radius: 1.5, stiffness: 2.0 },
        BlendMetaElemSpec { position: [1.0, 0.0, 0.5], radius: 0.8, stiffness: 1.5 },
    ];
    let metaballs = [BlendMetaBallSpec { name: "Slime", threshold: 0.45, elems: &elems, location: [-2.0, 0.0, 0.0] }];

    let raw = export_ext141_blend(Some(&world), &curves, &metaballs, false).unwrap();
    let zstd = export_ext141_blend(Some(&world), &curves, &metaballs, true).unwrap();
    fs::write(format!("{out_dir}/ext141_raw.blend"), raw).unwrap();
    fs::write(format!("{out_dir}/ext141_zstd.blend"), zstd).unwrap();
    println!("W141_WRITTEN");
}
