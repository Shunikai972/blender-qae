#![forbid(unsafe_code)]
//! Uniform parent-hair path samples. Input and output use the same coordinate basis.
use aether_core::AetherError;

pub fn sample_parent_hair(keys: &[[f64; 3]], u: f64, bspline: bool) -> Result<[f64; 3], AetherError> {
    let bad = || AetherError::InvalidInput("Invalid parent hair keys or time".into());
    if !(2..=4096).contains(&keys.len()) || !(0.0..=1.0).contains(&u) {
        return Err(bad());
    }
    let last = keys.len() - 1;
    let x = u * last as f64;
    let i = (x as usize).min(last - 1);
    let t = x - i as f64;
    let s = 1.0 - t;
    let weights = if bspline {
        [s.powi(3)/6.0, (4.0 - 6.0*t*t + 3.0*t.powi(3))/6.0,
         (4.0 - 6.0*s*s + 3.0*s.powi(3))/6.0, t.powi(3)/6.0]
    } else {
        // Hermite tangents with Blender KEY_CARDINAL tension.
        let a = 0.71 * t * s * s;
        let b = 0.71 * t * t * s;
        [-a, s*s*(1.0+2.0*t)+b, t*t*(1.0+2.0*s)+a, -b]
    };
    let ids = [i.saturating_sub(1), i, i+1, (i+2).min(last)];
    let p: [f64; 3] = std::array::from_fn(|k| (0..4).map(|j| weights[j] * keys[ids[j]][k]).sum());
    if p.iter().all(|v| v.is_finite()) { Ok(p) } else { Err(bad()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_and_finite() {
        let keys = [[0.;3],[1.;3]];
        assert!(sample_parent_hair(&keys, f64::NAN, false).is_err());
        assert!(sample_parent_hair(&keys[..1], 0., true).is_err());
        assert!(sample_parent_hair(&keys, 1.01, true).is_err());
        assert!(sample_parent_hair(&[[f64::INFINITY;3],[0.;3]], 0.5, false).is_err());
        assert_eq!(sample_parent_hair(&keys,0.,false).unwrap(),keys[0]);
        assert_eq!(sample_parent_hair(&keys,1.,false).unwrap(),keys[1]);
    }
}
