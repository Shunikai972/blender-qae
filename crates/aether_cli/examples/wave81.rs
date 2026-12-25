#![forbid(unsafe_code)]
use aether_depsgraph::{DegComponent, DegNodeKey, Depsgraph};
use aether_geometry::Mesh;
use aether_sculpt::{apply_sculpt_stroke, BrushFalloff, SculptBrush, SculptStrokeParams};

fn main() {
    let keys = ["Parent", "Child", "Tip", "Other"].map(|name| DegNodeKey {
        object_name: name.into(),
        component: DegComponent::Transform,
    });
    let mut graph = Depsgraph::default();
    graph.add_relation(keys[0].clone(), keys[1].clone());
    graph.add_relation(keys[1].clone(), keys[2].clone());
    graph.add_node(keys[3].clone());
    graph.mark_evaluated().unwrap();
    let mut positions = [0.; 4];
    let mut passes = vec![];
    for (index, value) in [(0, 2.), (1, -5.), (3, 8.)] {
        graph.tag_dirty(&keys[index]);
        let order = graph.mark_evaluated().unwrap();
        let mut names = vec![];
        for k in order {
            let i = keys.iter().position(|key| key == &k).unwrap();
            let local = if i == index { value } else { 0. };
            positions[i] = local + if i == 1 || i == 2 { positions[i - 1] } else { 0. };
            names.push(k.object_name);
        }
        passes.push((names, positions));
    }
    let verts = [-3., -2.5, -2., 0., 2., 2.5, 3.].map(|x| [x, 0., 0.]);
    let mut m = Mesh::new("Grab", verts.to_vec(), vec![]);
    apply_sculpt_stroke(
        &mut m,
        &mut [0.; 7],
        &SculptStrokeParams {
            brush: SculptBrush::Grab,
            center: [2., 0., 0.],
            delta: [0., 0., 1.],
            radius: 1.,
            strength: 1.,
            falloff: BrushFalloff::Linear,
            symmetry_x: true,
            symmetry_y: false,
            symmetry_z: false,
            pinch_factor: 0.5,
        },
    );
    println!("{}", serde_json::json!([passes, m.vertices]));
}
