#![forbid(unsafe_code)]
use aether_physics::{ClothSimulation, implicit::{Step, springs, pressure}};
use aether_geometry::Mesh;
use aether_math::Vec3;

fn main() {
    let mut rows = vec![];
    for p in [0.,3.,-3.] {
        let mut sim = ClothSimulation::from_mesh(Mesh::create_box("Cube",[2.;3]), [], 0.);
        sim.gravity = if p==0. {[0.,0.,-0.00981]} else {[0.;3]};
        let links = springs(&sim.mesh,7.5,7.5,0.0125,5.);
        let mut velocity = vec![Vec3::ZERO;8];
        let step = Step{dt:0.2,mass:1.,drag:0.01,thickness:0.,max_iterations:100};
        let mut values = vec![];
        for frame in 1..=6 {
            if frame>1 {
                for _ in 0..5 {
                    let ratio=8./sim.mesh.signed_volume();
                    let f=pressure(&sim.mesh,p+ratio-1.,0.,ratio,Vec3::ZERO,Vec3::ZERO,None).unwrap();
                    step.solve(&mut sim,&mut velocity,&links,&f).unwrap();
                }
            }
            values.push(if p==0. {sim.mesh.vertices.iter().map(|v|v[2]).sum::<f64>() / 8.}
                        else {sim.mesh.signed_volume()});
        }
        rows.push(values);
    }
    println!("{rows:?}");
}
