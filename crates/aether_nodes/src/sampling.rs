//! Constant-density RANDOM and axis-aligned GRID distributions.
#[cfg(test)]
use aether_geometry::Mesh;
const LIMIT: usize = 1_000_000;

// Blender noise::hash(triangle, seed) and BLI_rand's 48-bit generator.
fn generator(i: u32, seed: u32) -> impl FnMut() -> f32 {
    let mut c = 0xdeadbf04u32;
    let mut a = c.wrapping_add(i);
    let mut b = c.wrapping_add(seed.wrapping_mul(5383843));
    macro_rules! mix {
        ($x:ident,$y:ident,$k:literal) => {
            $x = ($x ^ $y).wrapping_sub($y.rotate_left($k))
        };
    }
    mix!(c, b, 14);
    mix!(a, c, 11);
    mix!(b, a, 25);
    mix!(c, b, 16);
    mix!(a, c, 4);
    mix!(b, a, 14);
    mix!(c, b, 24);
    let mut state = ((c as u64) << 16) | 0x330e;
    move || {
        state = state.wrapping_mul(0x5deece66d).wrapping_add(11) & 0xffffffffffff;
        (state >> 17) as f32 / 2147483648.
    }
}
#[path = "codex_geometry/distribute.rs"]
mod distribute;
pub(super) use distribute::evaluate as surface_node;
pub(crate) fn hash_two(a:u32,b:u32)->u32{distribute::lookup_hash(&[a,b])}
#[path = "codex_geometry/volume.rs"]
mod sparse_volume;
pub(super) use sparse_volume::node as volume_node;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn distribution_budgets_and_spacing() {
        let mesh = Mesh::create_box("Cube", [2.; 3]);
        assert!(surface_node(&mesh, &[("Density".into(),crate::CatalogValue::Float(1e15))].into()).is_err());
        let sockets=|v:Vec<f64>|std::collections::BTreeMap::from([
            ("Volume".into(),crate::CatalogValue::Grid{values:v,dims:[2,1,1],voxel_size:1.,origin:[0.;3]}),
            ("Spacing".into(),crate::CatalogValue::Vec3([0.5;3])),("Threshold".into(),crate::CatalogValue::Float(0.5))]);
        assert!(volume_node(&sockets(vec![1.])).is_err());
        let points=volume_node(&sockets(vec![1.,0.])).unwrap();
        assert_eq!(points.vertices.len(), 8);
        assert!(points.vertices.iter().all(|p| p[0] < 1.));
    }
}
