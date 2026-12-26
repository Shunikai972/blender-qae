#![forbid(unsafe_code)]
use aether_io::alembic_seq::{inspect_ogawa, OgawaTimeSelect};
use std::fs;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let b = fs::read(std::env::args_os().nth(1).ok_or("archive path")?)?;
    let mut ix = inspect_ogawa(&b)?;
    let instances = ix.resolved_instances()?;
    assert_eq!(instances.len(), 2);
    for &(path, source) in &instances {
        for frame in 1..=3 {
            let time = frame as f64 / 24.;
            let mode = OgawaTimeSelect::Nearest;
            let read = |key| -> Result<&[u8], Box<dyn std::error::Error>> {
                let (p, n) = ix.shape_property_at(path, key, time, mode)?.ok_or("property")?;
                let (q, m) = ix.shape_property_at(source, key, time, mode)?.ok_or("prototype")?;
                assert!(std::ptr::eq(p, q) && n == m);
                Ok(p.payload(n).ok_or("payload")?)
            };
            let topology = |key| -> Result<Vec<i32>, Box<dyn std::error::Error>> {
                let data = read(key)?;
                assert_eq!(data.len() % 4, 0);
                Ok(data.chunks_exact(4).map(|a| i32::from_le_bytes(a.try_into().unwrap())).collect())
            };
            let mut ids = topology("/.geom/.faceIndices")?;
            let counts = topology("/.geom/.faceCounts")?;
            let mut remaining = &mut ids[..];
            for count in &counts {
                let (face, rest) = remaining.split_at_mut(usize::try_from(*count)?);
                face.reverse();
                remaining = rest;
            }
            assert!(remaining.is_empty());
            let matrix = ix.world_xform_at(path, time, mode)?;
            let raw = read("/.geom/P")?;
            assert_eq!(raw.len() % 12, 0);
            let mut points = Vec::new();
            for point in raw.chunks_exact(12) {
                let mut v = [1.; 4];
                for (i, c) in point.chunks_exact(4).enumerate() {
                    v[i] = f32::from_le_bytes(c.try_into()?) as f64;
                }
                let p: [f64; 3] = std::array::from_fn(|j| (0..4).map(|k| v[k] * matrix[k * 4 + j]).sum());
                points.push([p[0], -p[2], p[1]]);
            }
            println!("{path} {source} {frame} {points:?}|{counts:?}|{ids:?}");
        }
    }
    let i = ix.objects.iter().position(|o| o.is_instance).unwrap();
    let self_path = ix.objects[i].path.clone();
    for invalid in [None, Some(self_path), Some("/missing".into())] {
        ix.objects[i].instance_source = invalid;
        assert!(ix.resolved_instances().is_err());
    }
    Ok(())
}
