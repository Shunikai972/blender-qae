//! Sweep an explicit profile separately over each spline. The historical
//! synthetic circular profile is handled by the legacy adapter, not this code.
use crate::{curve_eval::ranges, CatalogValue as V};
use aether_geometry::{AttributeValues as A, Face, Mesh};
use aether_math::Vec3;
use std::collections::BTreeMap;

fn rotate(n: Vec3, axis: Vec3, angle: f64) -> Vec3 {
    let (s,c) = angle.sin_cos();
    n*c + axis.cross(n)*s + axis*(axis.dot(n)*(1.-c))
}

fn transport(n: Vec3, before: Vec3, after: Vec3) -> Vec3 {
    let axis = before.cross(after);
    let s = axis.length();
    if s <= 1e-14 { return n; }
    rotate(n, axis/s, s.atan2(before.dot(after))).normalize()
}

// Repeated points keep their adjacent nonzero segment. A true cusp uses the
// outgoing direction, not a division by the near-zero sum of two unit vectors.
pub(crate) fn frames(pos: &[Vec3], cyclic: bool) -> (Vec<Vec3>, Vec<Vec3>) {
    let n=pos.len();
    let mut t=vec![Vec3::Z;n];
    let first=(0..n.saturating_sub(1)).find(|&j|pos[j].distance(pos[j+1])>=1e-9);
    if let Some(i)=first {
        let mut last=(pos[i+1]-pos[i]).normalize();
        t[..=i].fill(last);
        let mut gap=false;
        let mut bisect=|a:Vec3,b:Vec3| {
            let d=b-a;
            if d.length()<1e-9 {gap=true;return last;}
            let dir=d.normalize();let pair=last+dir;
            let ans=if gap||pair.length()<2e-7{dir}else{pair.normalize()};
            gap=false;last=dir;ans
        };
        for j in i+1..n-1 {t[j]=bisect(pos[j],pos[j+1]);}
        if cyclic {
            t[n-1]=bisect(pos[n-1],pos[0]);t[0]=bisect(pos[0],pos[1]);
        } else {
            t[n-1]=if pos[n-2].distance(pos[n-1])>=1e-9{(pos[n-1]-pos[n-2]).normalize()}else{last};
        }
    }
    let mut norms=Vec::with_capacity(n);
    let first=t[0];
    norms.push(if first.x.abs()+first.y.abs()<1e-4{Vec3::X}else{Vec3::new(first.y,-first.x,0.).normalize()});
    for j in 1..n {norms.push(transport(norms[j-1],t[j-1],t[j]));}
    if cyclic && n>1 {
        let seam=transport(norms[n-1],t[n-1],t[0]);
        let corr=t[0].dot(seam.cross(norms[0])).atan2(seam.dot(norms[0]));
        for (i,no) in norms.iter_mut().enumerate(){*no=rotate(*no,t[i],corr*i as f64/n as f64);}
    }
    (t,norms)
}

pub(super) fn sweep(m:&Mesh,params:&BTreeMap<String,V>) -> Result<Mesh,&'static str> {
    let mut main=crate::evaluate_spline(m).ok_or("invalid path")?;
    let Some(profile)=params.get("Profile Curve") else {
        // Curve type, resolution and knot vectors are curve-domain settings,
        // not mesh point attributes on a wire result.
        main.custom_attributes.retain(|a|matches!(a.domain.as_str(),"POINT"|"EDGE"));
        return Ok(main);
    };
    let V::Geometry(pr)=profile else{return Err("profile must be curve geometry")};
    let pr=crate::evaluate_spline(pr).ok_or("invalid profile")?;
    let fill=match params.get("Fill Caps"){None=>false,Some(V::Bool(v))=>*v,_=>return Err("boolean Fill Caps required")};
    let field=|key:&str|->Result<&[f32],&'static str>{
        match m.custom_attributes.iter().find(|a|a.name==key&&a.domain=="POINT").map(|a|&a.values){
            Some(A::Float(v)) if v.len()==m.vertices.len()&&main.vertices==m.vertices=>Ok(v),
            _=>Err("control field needs matching evaluated poly points"),
        }
    };
    let mut scale=1.;let mut scale_values=None;
    match params.get("Scale"){
        None=>{},Some(V::Float(x))=>scale=*x,Some(V::Int(x))=>scale=*x as f64,
        Some(V::Text(name))=>scale_values=Some(field(name)?),_=>return Err("invalid scale"),
    }
    let tilt=if m.custom_attributes.iter().any(|a|a.name=="tilt"){Some(field("tilt")?)}else{None};
    let mut verts=Vec::new();let mut edges=Vec::new();let mut faces=Vec::new();
    let profiles=ranges(&pr);
    for (r,cyclic) in ranges(&main) {
        let points:Vec<_>=main.vertices[r.clone()].iter().copied().map(Vec3::from_array).collect();
        if points.is_empty(){continue;}
        let (tan,normal)=frames(&points,cyclic);let nr=points.len();
        let ns=if cyclic&&nr>2{nr}else{nr-1};
        for (u,closed) in &profiles {
            let p=&pr.vertices[u.clone()];let k=p.len();if k==0{continue;}
            if nr.checked_mul(k).and_then(|v|v.checked_add(verts.len())).is_none_or(|v|v>1_000_000){return Err("sweep budget exceeded");}
            let ks=if *closed&&k>2{k}else{k-1};
            let base=verts.len();
            let index=|i:usize,j:usize|(base+i*k+j) as u32;
            for i in 0..nr {
                let t=tan[i];let v=if let Some(ts)=tilt{rotate(normal[i],t,ts[r.start+i] as f64)}else{normal[i]};
                let b=t.cross(v).normalize();let s=scale_values.map_or(scale,|x|x[r.start+i] as f64);
                for q in p {let a=points[i]+(v*q[0]+b*q[1]+t*q[2])*s;
                    if !a.length().is_finite(){return Err("non-finite profile output");}verts.push(a.to_array());}
            }
            for j in 0..k {for i in 0..ns{edges.push([index(i,j),index((i+1)%nr,j)]);}}
            for i in 0..nr{for j in 0..ks{edges.push([index(i,j),index(i,(j+1)%k)]);}}
            let mut add=|vertices|faces.push(Face{vertices,material_index:0,smooth:true});
            for i in 0..ns{for j in 0..ks{let h=(i+1)%nr;let l=(j+1)%k;add(vec![index(i,j),index(i,l),index(h,l),index(h,j)]);}}
            if fill&&!cyclic&&*closed&&k>2{add((0..k).rev().map(|j|index(0,j)).collect());add((0..k).map(|j|index(nr-1,j)).collect());}
        }
    }
    let mut out=Mesh::new("Swept",verts,faces);out.edges=edges;Ok(out)
}
