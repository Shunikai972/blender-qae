//! Ear clipping for simple 3D polygons projected onto their dominant Newell plane.
//! Beauty chooses the highest area/perimeter ear available at each step;
//! this is a geometric-quality approximation, not Blender's exact flip schedule.
use aether_math::Vec3;
type P=[f64;2];
fn cross(a:P,b:P,c:P)->f64{(b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])}
fn d(a:P,b:P)->f64{(a[0]-b[0]).hypot(a[1]-b[1])}
fn intersects(a:P,b:P,c:P,dv:P,eps:f64)->bool{
    let (a1,a2,b1,b2)=(cross(a,b,c),cross(a,b,dv),cross(c,dv,a),cross(c,dv,b));
    if a1*a2<0.&&b1*b2<0.{return true;}
    let on=|a:P,b:P,c:P,q:f64|q.abs()<=eps&&c[0]>=a[0].min(b[0])-eps&&c[0]<=a[0].max(b[0])+eps&&c[1]>=a[1].min(b[1])-eps&&c[1]<=a[1].max(b[1])+eps;
    on(a,b,c,a1)||on(a,b,dv,a2)||on(c,dv,a,b1)||on(c,dv,b,b2)
}
pub(crate) fn triangulate(points:&[Vec3],beauty:bool)->Result<Vec<[usize;3]>,&'static str>{
    let n=points.len();if !(3..=256).contains(&n)||points.iter().any(|p|!p.length().is_finite()){return Err("invalid or oversized polygon")}
    let base=points[0];
    let mut normal=Vec3::ZERO;
    for i in 0..n{normal=normal+(points[i]-base).cross(points[(i+1)%n]-base);}
    if normal.length_sq()<=1e-28{return Err("degenerate polygon")}
    let axis=(0..3).max_by(|&a,&b|normal.to_array()[a].abs().total_cmp(&normal.to_array()[b].abs())).unwrap();
    let mut p:Vec<P>=points.iter().map(|q|{let v=(*q-base).to_array();[v[(axis+1)%3],v[(axis+2)%3]]}).collect();
    let extent=p.iter().flatten().map(|x|x.abs()).fold(0.,f64::max);
    if extent==0.||!extent.is_finite(){return Err("invalid projection")}
    for v in &mut p{v[0]/=extent;v[1]/=extent;}
    let eps=1e-12;
    let signed=(0..n).map(|i|cross([0.;2],p[i],p[(i+1)%n])).sum::<f64>();
    if signed.abs()<=eps{return Err("degenerate projected polygon")}
    let winding=signed.signum();
    for a in 0..n{
        let b=(a+1)%n;
        if d(p[a],p[b])<=eps{return Err("repeated polygon point")}
        for c in a+1..n{let e=(c+1)%n;if a==c||a==e||b==c||b==e{continue}
            if intersects(p[a],p[b],p[c],p[e],eps){return Err("self-intersecting polygon")}
        }
    }
    let mut rings:Vec<usize>=(0..n).collect();
    let mut tris=Vec::with_capacity(n-2);
    while rings.len()>3{
        let mut best=None::<(usize,[usize;3],f64)>;let k=rings.len();
        for j in 0..k{
            let ids=[rings[(j+k-1)%k],rings[j],rings[(j+1)%k]];
            let [a,b,c]=ids.map(|i|p[i]);let area=winding*cross(a,b,c);
            if area<=eps {continue;}
            if rings.iter().any(|i|!ids.contains(i)&&{
                let q=p[*i];winding*cross(a,b,q)>=-eps&&winding*cross(b,c,q)>=-eps&&winding*cross(c,a,q)>=-eps
            }){continue}
            let rank=area/(d(a,b)+d(b,c)+d(c,a));
            let improve=best.as_ref().is_none_or(|(_,_,r)|rank>*r);
            if improve{best=Some((j,ids,rank))}
            if !beauty{break}
        }
        let Some((j,ids,_))=best else{return Err("degenerate or unsupported polygon ear")};
        tris.push(ids);rings.remove(j);
    }
    let end=[rings[0],rings[1],rings[2]];
    if winding*cross(p[end[0]],p[end[1]],p[end[2]])<=eps{return Err("degenerate final triangle")}
    tris.push(end);Ok(tris)
}
