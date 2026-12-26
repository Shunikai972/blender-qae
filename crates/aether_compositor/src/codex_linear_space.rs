//! Scene/display-linear colorimetric conversions, not display transfer functions.
//! Blender v5.2.2 release/datafiles/colormanagement/config.ocio MatrixTransforms,
//! ACES RGB chromaticities and the Bradford D60-to-D65 adaptation selected there.
use crate::{check_image, ImageBuffer};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LinearSpace {
    Rec709, P3D65, Rec2020, XyzD65, AcesAp0, AcesCg,
}

type M = [[f64; 3]; 3];
const ID: M = [[1.,0.,0.],[0.,1.,0.],[0.,0.,1.]];
fn mv(m: M, v: [f64; 3]) -> [f64; 3] {
    m.map(|r| r[0]*v[0] + r[1]*v[1] + r[2]*v[2])
}
fn product(a: M, b: M) -> M {
    std::array::from_fn(|r| std::array::from_fn(|c|
        a[r][0]*b[0][c] + a[r][1]*b[1][c] + a[r][2]*b[2][c]))
}
fn diagonal(v: [f64; 3]) -> M { [[v[0],0.,0.],[0.,v[1],0.],[0.,0.,v[2]]] }
/// All matrices inverted in this module are fixed and nonsingular.
fn inverse([[a,b,c],[d,e,f],[g,h,i]]: M) -> M {
    let v = [[e*i-f*h,c*h-b*i,b*f-c*e],[f*g-d*i,a*i-c*g,c*d-a*f],[d*h-e*g,b*g-a*h,a*e-b*d]];
    let det = a*v[0][0]+b*v[1][0]+c*v[2][0];
    v.map(|r| r.map(|x| x/det))
}
fn white(x: f64, y: f64) -> [f64; 3] { [x/y, 1., (1.-x-y)/y] }

fn aces_to_d65(p: [[f64; 2]; 3]) -> M {
    // Unscaled XYZ columns formed from chromaticity coordinates (valid for AP0's y<0).
    let base = [p.map(|v| v[0]), p.map(|v| v[1]), p.map(|v| 1.-v[0]-v[1])];
    let d60 = white(0.32168, 0.33767);
    let rgb_to_d60 = product(base,diagonal(mv(inverse(base),d60)));
    let bfd = [[0.8951,0.2664,-0.1614],[-0.7502,1.7135,0.0367],[0.0389,-0.0685,1.0296]];
    let a = mv(bfd,d60);
    let b = mv(bfd,white(0.3127,0.3290));
    let adapt = product(inverse(bfd),product(diagonal(std::array::from_fn(|i| b[i]/a[i])),bfd));
    product(adapt,rgb_to_d60)
}
fn to_xyz(s: LinearSpace) -> M {
    use LinearSpace::*;
    match s {
        XyzD65 => ID,
        Rec709 => inverse([[3.2409699,-1.5373832,-0.4986108],[-0.9692436,1.8759675,0.0415551],[0.0556301,-0.2039770,1.0569715]]),
        P3D65 => inverse([[2.4934969,-0.9313836,-0.4027108],[-0.8294890,1.7626641,0.0236247],[0.0358458,-0.0761724,0.9568845]]),
        Rec2020 => inverse([[1.7166512,-0.3556708,-0.2533663],[-0.6666844,1.6164812,0.0157685],[0.0176399,-0.0427706,0.9421031]]),
        AcesAp0 => aces_to_d65([[0.7347,0.2653],[0.0,1.0],[0.0001,-0.077]]),
        AcesCg => aces_to_d65([[0.713,0.293],[0.165,0.830],[0.128,0.044]]),
    }
}
/// RGB is neither clamped nor unpremultiplied. The matrix is linear, and alpha
/// stays bit-for-bit unchanged, including in transparent HDR pixels.
pub fn convert(img: &ImageBuffer, from: LinearSpace, to: LinearSpace) -> Result<ImageBuffer,String> {
    check_image(img)?;
    if from == to { return Ok(img.clone()); }
    let m = product(inverse(to_xyz(to)),to_xyz(from));
    let mut out = img.clone();
    for p in &mut out.pixels {
        let c = mv(m,[p[0] as f64,p[1] as f64,p[2] as f64]).map(|v| v as f32);
        if !c.iter().all(|v| v.is_finite()) { return Err("Color conversion exceeds float32 range".into()); }
        p[..3].copy_from_slice(&c);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn roundtrip_hdr_and_alpha() {
        use LinearSpace::*;
        let img = ImageBuffer {width:2,height:1,pixels:vec![[2.5,-0.25,0.7,0.],[0.55,0.3,1.4,0.58]]};
        for a in [Rec709,P3D65,Rec2020,XyzD65,AcesAp0,AcesCg] {
            for b in [Rec709,P3D65,Rec2020,XyzD65,AcesAp0,AcesCg] {
                let x = convert(&convert(&img,a,b).unwrap(),b,a).unwrap();
                for (p,q) in x.pixels.iter().zip(&img.pixels) {
                    assert_eq!(p[3].to_bits(),q[3].to_bits());
                    for c in 0..3 { assert!((p[c]-q[c]).abs()<1e-6); }
                }
            }
        }
    }
    #[test] fn rejects_nonfinite_and_overflow() {
        let bad = ImageBuffer::solid(1,1,[f32::NAN,0.,0.,1.]);
        assert!(convert(&bad,LinearSpace::Rec709,LinearSpace::Rec709).is_err());
        let big = ImageBuffer::solid(1,1,[f32::MAX,-f32::MAX,0.,1.]);
        assert!(convert(&big,LinearSpace::XyzD65,LinearSpace::Rec709).is_err());
    }
}