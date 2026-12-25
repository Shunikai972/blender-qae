#![forbid(unsafe_code)]
use aether_geometry::{Face, Mesh};
use aether_materials::{ShaderLink, ShaderNode, ShaderNodeKind as K, ShaderNodeTree};
use aether_render::gpu::pathtrace::{
    render_gpu_shader_trees, GpuPathTraceConfig, GpuPathTraceObject,
};
fn main() {
    let cases = [
        K::MathAdd { constant: 0.2 },
        K::MathSubtract { constant: 0.2 },
        K::MathMultiply { constant: 0.2 },
        K::MathDivide { constant: 0.7 },
        K::MathPower { exponent: 2. },
        K::MathMin { constant: 0.2 },
        K::MathMax { constant: 0.7 },
        K::MathAtan2,
        K::MathModulo { divisor: 0.2 },
        K::MathSnap { increment: 0.2 },
        K::MathPingPong { scale: 0.25 },
        K::MathSine,
        K::MathCosine,
        K::MathTan,
        K::MathSqrt,
        K::MathAbs,
        K::MathFract,
        K::MathRadians,
        K::MathDegrees,
        K::MathExp,
        K::MathDivide { constant: 0. },
        K::Invert,
        K::Gamma { gamma: 2. },
        K::RgbToBw,
        K::BrightContrast {
            bright: 0.1,
            contrast: 0.2,
        },
    ];
    let mut meshes = Vec::new();
    let mut trees = Vec::new();
    for (i, kind) in cases.into_iter().enumerate() {
        let x = (i % 5) as f64 * 0.4 - 0.8;
        let y = 0.8 - (i / 5) as f64 * 0.4;
        meshes.push(Mesh::new(
            "tile",
            [[-1., -1.], [1., -1.], [1., 1.], [-1., 1.]]
                .map(|[u, v]| [x + 0.195 * u, y + 0.195 * v, 0.])
                .to_vec(),
            vec![Face {
                vertices: vec![0, 1, 2, 3],
                material_index: 0,
                smooth: false,
            }],
        ));
        let value = match i {
            15 => -0.37,
            16 => 1.37,
            17 => 37.,
            18 => 0.01,
            19 => -1.,
            _ => 0.37,
        };
        let node = |id: &str, kind| ShaderNode {
            id: id.into(),
            kind,
        };
        let link = |from: &str, to: &str, key: &str| ShaderLink {
            from: from.into(),
            to: to.into(),
            to_socket: key.into(),
        };
        let mut nodes = vec![
            node(
                "emission",
                K::Emission {
                    color: [0.; 3],
                    strength: 1.,
                },
            ),
            node("op", kind),
        ];
        let mut links = vec![link("op", "emission", "Color")];
        if i < 21 {
            nodes.push(node("value", K::ValueFloat { value }));
            links.push(link("value", "op", "Value"));
        } else {
            nodes.push(node(
                "value",
                K::RgbConstant {
                    rgb: [0.2, 0.4, 0.7],
                },
            ));
            links.push(link("value", "op", "Color"));
        }
        if i == 7 {
            nodes.push(node("second", K::ValueFloat { value: 0.7 }));
            links.push(link("second", "op", "Value2"));
        }
        trees.push(ShaderNodeTree {
            name: i.to_string(),
            output_node: Some("emission".into()),
            nodes,
            links,
        });
    }
    let objs: Vec<_> = meshes
        .iter()
        .map(|mesh| GpuPathTraceObject {
            mesh,
            albedo: [1.; 3],
            roughness: 1.,
            metallic: 0.,
            emission: 0.,
        })
        .collect();
    let cfg = GpuPathTraceConfig {
        width: 100,
        height: 100,
        samples_per_pixel: 4,
        max_bounces: 2,
        seed: 123,
        cam_pos: [0.0, 0.0, 3.0],
        cam_target: [0.0, 0.0, 0.0],
        fov_deg: 2.0 * (1.0f32 / 3.0).atan().to_degrees(),
        aperture: 0.0,
        focus_dist: 3.0,
        sun_dir: [0.0, 0.0, 1.0],
        sun_intensity: 3.5,
        cam_pos_end: None,
        cam_target_end: None,
        fog_density: 0.0,
        fog_color: [0.5; 3],
        use_aces: false,
    };

    let pixels = render_gpu_shader_trees(&objs, &cfg, None, &trees, &[]).unwrap();
    let rgb: Vec<_> = (0..25)
        .map(|i| {
            let p = 4 * ((10 + i / 5 * 20) * 100 + 10 + i % 5 * 20);
            &pixels[p..p + 3]
        })
        .collect();
    println!("{rgb:?}");
}
