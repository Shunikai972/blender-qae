#![forbid(unsafe_code)]
use aether_geometry::{Face, Mesh, UvLayer};
use aether_io::{
    ogawa_scene::export_ogawa_scene, openvdb::write_vdb_zip, usdc::*, vdb_dense::read_dense_grid,
};
use aether_sculpt::{apply_sculpt_stroke_with_hardness, BrushFalloff, SculptStrokeParams};
use std::fs;

fn main() {
    let dir = std::path::PathBuf::from(std::env::args().nth(1).unwrap());
    let cube = Mesh::create_box("Box", [2.; 3]);
    let samples = [0., 1.].map(|i| TrsSample {
        frame: 1. + 24. * i,
        translation: [2. * i, 4. * i, 6. * i],
        rotation_xyz: [30. * i, 20. * i, 90. * i],
        scale: [1. + i, 1. + 2. * i, 1. + 3. * i],
    });
    fs::write(
        dir.join("trs.usdc"),
        export_usdc_trs(&[("Cube", &cube, [0.; 3])], &samples).unwrap(),
    )
    .unwrap();
    let mut meshes = vec![
        cube.clone(),
        Mesh::new(
            "Tri",
            vec![[0.; 3], [1., 0., 0.], [0., 1., 0.]],
            vec![Face {
                vertices: vec![0, 1, 2],
                smooth: false,
                material_index: 0,
            }],
        ),
        cube,
    ];
    for (i, m) in meshes.iter_mut().enumerate() {
        m.uv_layers = vec![UvLayer {
            name: "UVMap".into(),
            face_corner_uvs: m
                .faces
                .iter()
                .map(|f| {
                    (0..f.vertices.len())
                        .map(|j| [i as f32 / 4., j as f32 / 4.])
                        .collect()
                })
                .collect(),
        }];
    }
    fs::write(
        dir.join("vary.abc"),
        export_ogawa_scene(&[("Morph", &meshes)], 24., 1).unwrap(),
    )
    .unwrap();
    let vdb = write_vdb_zip(
        "density",
        1.,
        &[([0, 0, 0], [1.; 512]), ([-1, 0, 0], [1.; 512])],
        0.,
    );
    let grid = read_dense_grid(&vdb, None).unwrap();
    assert_eq!(grid.values, vec![1.; 1024]);
    fs::write(dir.join("signed.vdb"), vdb).unwrap();
    let mut engine = aether_mcp::AetherEngine::new(".");
    let result = engine
        .call_tool(
            "operator.execute",
            &serde_json::json!({"idname":"object.volume_import",
        "params":{"filepath":dir.join("signed.vdb"),"threshold":0.5}}),
        )
        .unwrap();
    let iso = &engine.scene.objects.values().next().unwrap().source_mesh;
    let bounds = iso.bounds();
    let surf = serde_json::json!([
        result["counts"],
        bounds.min.to_array(),
        bounds.max.to_array(),
        iso.polygon_area_sum(),
        iso.signed_volume()
    ]);
    let mut out = vec![];
    type Dab = (
        Vec<[f64; 3]>,
        Vec<Vec<u32>>,
        String,
        [f64; 3],
        [bool; 3],
        Vec<f32>,
        f64,
    );
    let cases: Vec<Dab> = serde_json::from_slice(&fs::read(dir.join("cases.json")).unwrap()).unwrap();
    for (points, polys, brush, c, sym, mut mask, hardness) in cases {
        let mut m = Mesh::new(
            "Sculpt",
            points,
            polys
                .into_iter()
                .map(|vertices| Face {
                    vertices,
                    material_index: 0,
                    smooth: true,
                })
                .collect(),
        );
        let make = match brush.as_str() {
            "Draw" => SculptStrokeParams::draw_dab,
            "Mask" => SculptStrokeParams::mask_dab,
            _ => SculptStrokeParams::inflate_dab,
        };
        let params = make(c, 0.75, 0.5, BrushFalloff::Linear, sym);
        apply_sculpt_stroke_with_hardness(&mut m, &mut mask, &params, hardness);
        out.push((m.vertices, mask));
    }
    println!(
        "{}",
        serde_json::json!({"origin":grid.origin,"size":grid.dims,"sculpt":out,"surface":surf})
    );
}
