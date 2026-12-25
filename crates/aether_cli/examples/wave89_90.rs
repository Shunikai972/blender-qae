#![forbid(unsafe_code)]
use aether_animation::{evaluate_nla_vec3, Action, Extrapolation, FCurve, Keyframe, NlaStrip};
use aether_geometry::Mesh;
use aether_sculpt::{apply_sculpt_stroke, BrushFalloff, SculptBrush, SculptStrokeParams};
use serde_json::json;

fn main() {
    // 1. FCurve Linear & Cycle extrapolation
    let mut fc = FCurve::new("location", 0);
    fc.insert_keyframe(Keyframe::linear(1.0, 2.0));
    fc.insert_keyframe(Keyframe::linear(11.0, 12.0));
    let lin_pre = fc.evaluate_with_extrapolation(-4.0, Extrapolation::Linear);
    let lin_post = fc.evaluate_with_extrapolation(21.0, Extrapolation::Linear);
    let cyc_post = fc.evaluate_with_extrapolation(16.0, Extrapolation::Cycle);

    // 2. NLA strip blend (influence=0.5)
    let mut act_a = Action::new("Base");
    act_a.set_keyframe("location", 0, Keyframe::linear(1.0, 0.0));
    act_a.set_keyframe("location", 0, Keyframe::linear(11.0, 10.0));
    let mut act_b = Action::new("Overlay");
    act_b.set_keyframe("location", 0, Keyframe::linear(1.0, 4.0));
    act_b.set_keyframe("location", 0, Keyframe::linear(11.0, 14.0));
    let strips = vec![
        NlaStrip { name: "A".into(), action: act_a, frame_start: 1.0, frame_end: 21.0, scale: 1.0, repeat: 1.0, influence: 1.0 },
        NlaStrip { name: "B".into(), action: act_b, frame_start: 1.0, frame_end: 21.0, scale: 1.0, repeat: 1.0, influence: 0.5 },
    ];
    let nla_f6 = evaluate_nla_vec3(&strips, "location", 6.0, [0.0; 3]);

    // 3. Sculpt brushes on UV sphere (Flatten, Smooth, Pinch, Clay, Grab, Scrape, Fill, Crease, Blob, DrawSharp, ElasticDeform)
    let sphere = Mesh::create_uv_sphere("Sp", 1.0, 16, 8);
    let mut results = serde_json::Map::new();
    for (name, brush, delta) in [
        ("grab", SculptBrush::Grab, [0.0, 0.0, 0.3]),
        ("smooth", SculptBrush::Smooth, [0.0; 3]),
        ("flatten", SculptBrush::Flatten, [0.0; 3]),
        ("pinch", SculptBrush::Pinch, [0.0; 3]),
        ("clay", SculptBrush::Clay, [0.0; 3]),
        ("scrape", SculptBrush::Scrape, [0.0; 3]),
        ("fill", SculptBrush::Fill, [0.0; 3]),
        ("crease", SculptBrush::Crease, [0.0; 3]),
        ("blob", SculptBrush::Blob, [0.0; 3]),
        ("draw_sharp", SculptBrush::DrawSharp, [0.0; 3]),
        ("elastic_deform", SculptBrush::ElasticDeform, [0.0, 0.0, 0.2]),
    ] {
        let mut m = sphere.clone();
        let mut mask = vec![0.0_f32; m.vertices.len()];
        let hit = apply_sculpt_stroke(&mut m, &mut mask, &SculptStrokeParams {
            brush,
            center: [0.0, 0.0, 1.0],
            delta,
            radius: 0.85,
            strength: 0.5,
            falloff: BrushFalloff::Smooth,
            symmetry_x: true,
            symmetry_y: false,
            symmetry_z: false,
            pinch_factor: 0.5,
        });
        results.insert(name.into(), json!({
            "affected": hit,
            "top_z": m.bounds().max.z,
            "vol": m.signed_volume(),
        }));
    }

    println!("{}", json!({
        "lin_pre": lin_pre,
        "lin_post": lin_post,
        "cyc_post": cyc_post,
        "nla_f6": nla_f6,
        "brushes": results,
    }));
}
