#![forbid(unsafe_code)]
//! Point-domain FLOAT_COLOR sculpt strokes on one visible mesh node.
//! Constant full-radius falloff, pressure one, dry MIX paint, no symmetry or texture.
//! See Blender sculpt_paint_color.cc and sculpt_smooth.cc.
type Color = [f32; 4];
type Point = [f32; 3];

#[derive(Clone, Copy)]
pub enum ColorBrush {
    Paint { rgb: Point, flow: f32 },
    Blur,
    SmearPinch { center: Point },
}

fn diff(a: Point, b: Point) -> Point {
    std::array::from_fn(|i| a[i] - b[i])
}
fn dot(a: Point, b: Point) -> f32 {
    a[0]*b[0]+a[1]*b[1]+a[2]*b[2]
}
fn length(v: Point) -> f32 {
    dot(v,v).sqrt()
}
fn tangent(v: Point, normal: Point) -> Point {
    let d = dot(v,normal);
    let p = std::array::from_fn(|i| v[i]-d*normal[i]);
    let len = length(p);
    if len == 0. { [0.;3] } else { p.map(|x| x/len) }
}

/// Compute a new buffer without changing the caller's data on error.
/// Edges are undirected. Normals must be unit vectors for the projection.
pub fn color_stroke(
    points: &[Point], normals: &[Point], edges: &[[usize;2]],
    original: &[Color], mask: &[f32], brush: ColorBrush,
    alpha: f32, steps: usize,
) -> Result<Vec<Color>, &'static str> {
    let n=points.len();
    let unit=|x: f32| (0.0..=1.0).contains(&x);
    if n==0 || n>250_000 || edges.len()>1_000_000 || steps==0 || steps>1024
        || original.len()!=n || mask.len()!=n || normals.len()!=n || !unit(alpha)
        || !mask.iter().copied().all(unit) || !original.iter().flatten().copied().all(unit)
        || points.iter().flatten().any(|x| !x.is_finite())
        || normals.iter().any(|&v| (length(v)-1.).abs()>1e-4 || !length(v).is_finite()) {
        return Err("invalid stroke inputs");
    }
    match brush {
        ColorBrush::Paint {rgb,flow} if !rgb.into_iter().all(unit) || !unit(flow) =>
            return Err("invalid paint"),
        ColorBrush::SmearPinch {center} if center.iter().any(|x| !x.is_finite()) =>
            return Err("invalid center"),
        _ => {}
    }
    let mut neighbors=vec![Vec::<usize>::new();n];
    for &[a,b] in edges {
        if a>=n || b>=n || a==b { return Err("invalid edge"); }
        neighbors[a].push(b);
        neighbors[b].push(a);
    }
    let mut work=n as u64;
    for list in &mut neighbors {
        list.sort_unstable();
        list.dedup();
        work+=(list.len() as u64).pow(2);
    }
    if work * steps as u64 > 100_000_000 { return Err("stroke budget exceeded"); }
    let mut current=original.to_vec();
    let mut next=current.clone();
    let mut coverage=vec![0.;n];
    let strength=alpha*alpha;
    if strength==0. { return Ok(current); }
    for step in 0..steps {
        if step==0 && !matches!(brush,ColorBrush::SmearPinch{..}) { continue; }
        for i in 0..n {
            let factor=(1.-mask[i])*strength;
            if factor==0. { next[i]=current[i]; continue; }
            let mut average=[0.;4];
            let mut total=0.;
            match brush {
                ColorBrush::Paint {rgb,flow} => {
                    let opacity=(1.-mask[i])*flow;
                    coverage[i]=opacity+(1.-opacity)*coverage[i];
                    let a=alpha*coverage[i];
                    let paint=[rgb[0],rgb[1],rgb[2],1.];
                    next[i]=std::array::from_fn(|d| (original[i][d]*(1.-a)+paint[d]*a).clamp(0.,1.));
                    continue;
                }
                ColorBrush::Blur => {
                    for &j in &neighbors[i] {
                        for d in 0..4 { average[d]+=current[j][d]; }
                        total+=1.;
                    }
                }
                ColorBrush::SmearPinch {center} => {
                    let axis=tangent(diff(center,points[i]),normals[i]);
                    for &j in &neighbors[i] {
                        for &k in &neighbors[j] {
                            if k==i {continue;}
                            let delta=diff(points[k],points[i]);
                            let cosine=dot(axis,tangent(delta,normals[i]));
                            if cosine>=0. {continue;}
                            let edge=length(diff(points[k],points[j]));
                            let scale=if edge>0. {strength/edge} else {1.};
                            let w=(1.+(length(delta)/strength-1.).abs())*scale*(cosine*cosine);
                            for d in 0..4 { average[d]+=current[k][d]*w; }
                            total+=w;
                        }
                    }
                }
            }
            if total>0. { average=average.map(|x| x/total); }
            next[i]=std::array::from_fn(|d| current[i][d]*(1.-factor)+average[d]*factor);
        }
        if next.iter().flatten().any(|v| !v.is_finite()) {return Err("nonfinite stroke");}
        std::mem::swap(&mut next,&mut current);
    }
    Ok(current)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn dab(brush:ColorBrush,steps:usize,edge:[usize;2])->Result<Vec<Color>, &'static str>{
        color_stroke(&[[0.;3],[1.,0.,0.]],&[[0.,0.,1.];2],&[edge],
            &[[0.,0.,0.,1.],[1.;4]],&[0.,1.],brush,0.5,steps)
    }
    #[test]
    fn blur_first_step_and_mask(){
        assert_eq!(dab(ColorBrush::Blur,1,[0,1]).unwrap()[0][0],0.);
        assert_eq!(dab(ColorBrush::Blur,2,[0,1]).unwrap(),vec![[0.25,0.25,0.25,1.],[1.;4]]);
    }
    #[test]
    fn paint_accumulates_over_original(){
        let brush=ColorBrush::Paint{rgb:[1.,0.,0.],flow:0.5};
        assert_eq!(dab(brush,3,[0,1]).unwrap()[0],[0.375,0.,0.,1.]);
    }
    #[test]
    fn smear_no_incoming_weight(){
        assert_eq!(dab(ColorBrush::SmearPinch{center:[0.;3]},1,[0,1]).unwrap()[0][3],0.75);
    }
    #[test]
    fn invalid_inputs(){
        assert!(dab(ColorBrush::Blur,1,[0,2]).is_err());
        assert!(dab(ColorBrush::Paint{rgb:[0.;3],flow:f32::NAN},3,[0,1]).is_err());
        assert!(dab(ColorBrush::Blur,0,[0,1]).is_err());
    }
}
