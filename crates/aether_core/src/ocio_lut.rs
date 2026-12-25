//! Pure-Rust Adobe/OCIO `.cube` 3D LUT parser & trilinear evaluator (`source/blender/datatoc` / OCIO).
use crate::AetherError;

#[derive(Debug, Clone)]
pub struct Lut3D {
    pub size: usize,
    pub domain_min: [f32; 3],
    pub domain_max: [f32; 3],
    pub table: Vec<[f32; 3]>,
}

impl Lut3D {
    pub fn parse_cube(text: &str) -> Result<Self, AetherError> {
        let mut size = 0usize;
        let mut domain_min = [0.0f32; 3];
        let mut domain_max = [1.0f32; 3];
        let mut table = Vec::new();
        for line in text.lines() {
            let t = line.trim();
            if t.is_empty() || t.starts_with('#') || t.starts_with("TITLE") {
                continue;
            }
            let parts: Vec<&str> = t.split_whitespace().collect();
            if parts[0] == "LUT_3D_SIZE" && parts.len() == 2 {
                size = parts[1].parse().map_err(|_| AetherError::ParseError("Invalid LUT_3D_SIZE".into()))?;
                if size < 2 || size > 65 {
                    return Err(AetherError::ParseError("Unsupported LUT_3D_SIZE".into()));
                }
            } else if parts[0] == "DOMAIN_MIN" && parts.len() == 4 {
                for i in 0..3 { domain_min[i] = parts[i + 1].parse().map_err(|_| AetherError::ParseError("Bad DOMAIN_MIN".into()))?; }
            } else if parts[0] == "DOMAIN_MAX" && parts.len() == 4 {
                for i in 0..3 { domain_max[i] = parts[i + 1].parse().map_err(|_| AetherError::ParseError("Bad DOMAIN_MAX".into()))?; }
            } else if parts.len() == 3 {
                let r = parts[0].parse().map_err(|_| AetherError::ParseError("Bad LUT value".into()))?;
                let g = parts[1].parse().map_err(|_| AetherError::ParseError("Bad LUT value".into()))?;
                let b = parts[2].parse().map_err(|_| AetherError::ParseError("Bad LUT value".into()))?;
                table.push([r, g, b]);
            }
        }
        if size == 0 || table.len() != size * size * size {
            return Err(AetherError::ParseError("LUT_3D_SIZE does not match entry count".into()));
        }
        Ok(Self { size, domain_min, domain_max, table })
    }

    pub fn sample(&self, rgb: [f32; 3]) -> [f32; 3] {
        let n = self.size;
        let map_c = |v: f32, lo: f32, hi: f32| -> (usize, usize, f32) {
            let t = ((v - lo) / (hi - lo).max(1e-6)).clamp(0.0, 1.0) * (n - 1) as f32;
            let i0 = t.floor() as usize;
            let i1 = (i0 + 1).min(n - 1);
            (i0, i1, t - i0 as f32)
        };
        let (r0, r1, fr) = map_c(rgb[0], self.domain_min[0], self.domain_max[0]);
        let (g0, g1, fg) = map_c(rgb[1], self.domain_min[1], self.domain_max[1]);
        let (b0, b1, fb) = map_c(rgb[2], self.domain_min[2], self.domain_max[2]);
        let at = |r: usize, g: usize, b: usize| self.table[r + n * (g + n * b)];
        let lerp3 = |a: [f32; 3], b: [f32; 3], t: f32| [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
        let c00 = lerp3(at(r0, g0, b0), at(r1, g0, b0), fr);
        let c10 = lerp3(at(r0, g1, b0), at(r1, g1, b0), fr);
        let c01 = lerp3(at(r0, g0, b1), at(r1, g0, b1), fr);
        let c11 = lerp3(at(r0, g1, b1), at(r1, g1, b1), fr);
        lerp3(lerp3(c00, c10, fg), lerp3(c01, c11, fg), fb)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cube_lut_trilinear_identity() {
        let mut cube = String::from("TITLE \"Id\"\nLUT_3D_SIZE 2\n");
        for b in [0, 1] { for g in [0, 1] { for r in [0, 1] { cube.push_str(&format!("{r}.0 {g}.0 {b}.0\n")); } } }
        let lut = Lut3D::parse_cube(&cube).unwrap();
        let s = lut.sample([0.25, 0.5, 0.75]);
        assert!((s[0] - 0.25).abs() < 1e-6 && (s[1] - 0.5).abs() < 1e-6 && (s[2] - 0.75).abs() < 1e-6);
        assert!(Lut3D::parse_cube("LUT_3D_SIZE 2\n0 0 0\n").is_err());
    }
}
