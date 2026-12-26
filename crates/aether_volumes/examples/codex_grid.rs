#![forbid(unsafe_code)]
use aether_volumes::grid::ScalarGrid;

fn main() {
    let mut rows = vec![];
    for frame in 1..=3 {
        let radius = 1.75 + 0.125 * frame as f64;
        let mut sdf = ScalarGrid::new([0.;3], 0.25, [1.]).unwrap();
        for x in 7..=9 {
            for y in -1..=1 {
                for z in -1..=1 {
                    let distance = ((x*x+y*y+z*z) as f64).sqrt() - radius/0.25;
                    sdf.values.insert([x,y,z], [distance.clamp(-1.,1.)]);
                }
            }
        }
        let p = [8,0,0];
        let [x,y,z] = sdf.gradient().get(p);
        rows.push([sdf.get(p)[0], x, y, z, sdf.laplacian().get(p)[0]]);
    }
    println!("{rows:?}");
}
