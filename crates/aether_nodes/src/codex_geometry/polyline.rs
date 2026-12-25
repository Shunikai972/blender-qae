//! Operations measured in arc length, per spline (never across a gap).
use crate::{curve_eval::ranges, CatalogValue as V};
use aether_geometry::Mesh;
use aether_math::Vec3;
use std::collections::BTreeMap;

const LIMIT:usize=1_000_000;
pub(super) fn convert(id:&str,m:&Mesh,p:&BTreeMap<String,V>)->Result<Mesh,&'static str>{
    let trim=id=="GeometryNodeTrimCurve"; let cloud=id=="GeometryNodeCurveToPoints";
    let mode=match p.get("Mode"){Some(V::Text(s))=>s.to_ascii_uppercase(),None=>(if trim{"FACTOR"}else if cloud{"EVALUATED"}else{"COUNT"}).to_string(),_=>return Err("invalid curve mode")};
    let scalar=|key:&str,default:f64|match p.get(key){None=>Ok(default),Some(V::Float(v)) if v.is_finite()=>Ok(*v),Some(V::Int(v))=>Ok(*v as f64),_=>Err("invalid curve parameter")};
    let evaluated=crate::evaluate_spline(m).ok_or("invalid spline or sample budget")?;
    let mut verts=Vec::new();let mut edges=Vec::new();
    for (r,cyclic) in ranges(&evaluated){
        let pts=&evaluated.vertices[r];let n=pts.len();if n==0{continue}
        let segments=if cyclic{n}else{n-1};
        let mut lengths=Vec::with_capacity(segments+1); lengths.push(0.);
        for i in 0..segments{
            let d=Vec3::from_array(pts[i]).distance(Vec3::from_array(pts[(i+1)%n]));
            if !d.is_finite(){return Err("non-finite curve length")}
            lengths.push(lengths[i]+d);
        }
        let total=*lengths.last().unwrap();
        let sample=|s:f64|{
            if s<=0.||segments==0{return pts[0]}
            if s>=total{return pts[segments%n]}
            let right=lengths.partition_point(|&x|x<=s);
            let l=right-1;let t=(s-lengths[l])/(lengths[right]-lengths[l]);
            std::array::from_fn(|k|pts[l][k]+(pts[right%n][k]-pts[l][k])*t)
        };
        let base=verts.len();
        if trim{
            let scale=match mode.as_str(){"FACTOR"=>total,"LENGTH"=>1.,_=>return Err("unknown trim mode")};
            let a=(scalar("Start",0.)?*scale).clamp(0.,total);
            let b=(scalar("End",1.)?*scale).clamp(0.,total);
            let b=if cyclic && b<a {b+total}else{b.max(a)};
            if base+n+2>LIMIT{return Err("trim budget exceeded")}
            verts.push(sample(a));
            if b>a{
                for &s in lengths.iter().skip(1){if a<s&&s<b{verts.push(sample(s));}}
                if b>total{
                    for &s in lengths.iter().skip(1){if total+s<b{verts.push(sample(s));}}
                }
                verts.push(sample(if b>total{b-total}else{b}));
            }
        }else if mode=="EVALUATED"{
            if base+n>LIMIT{return Err("evaluated budget exceeded")} verts.extend_from_slice(pts);
        }else{
            let count=match mode.as_str(){
                "COUNT"=>match p.get("Count"){None=>10,Some(V::Int(v))=>(*v).max(1) as usize,_=>return Err("Count expects integer")},
                "LENGTH"=>{
                    let step=scalar("Length",0.1)?.max(0.);
                    let keep_last=match p.get("Keep Last Segment"){None=>!cloud,Some(V::Bool(v))=>*v,_=>return Err("Keep Last Segment expects bool")};
                    if step==0.{1}else{((total/step).floor() as usize).saturating_add(1).max(if keep_last{2}else{1})}
                },_=>return Err("unknown resample mode")
            };
            if count>LIMIT-base{return Err("resample budget exceeded")}
            let div=if cyclic{count}else{count.saturating_sub(1).max(1)};
            for i in 0..count{verts.push(sample(total*i as f64/div as f64));}
        }
        if !cloud{
            let end=verts.len();
            for i in base+1..end{edges.push([(i-1) as u32,i as u32]);}
            if cyclic&&!trim&&end-base>2{edges.push([(end-1) as u32,base as u32]);}
        }
    }
    let mut out=Mesh::new(id,verts,vec![]);out.edges=edges;Ok(out)
}
