use crate::CatalogValue as V;
use aether_geometry::{AttributeValues,Face,Mesh};
use aether_math::Vec3;
use std::collections::{BTreeMap,BTreeSet};

fn tri(m:&Mesh,params:&BTreeMap<String,V>)->Result<Mesh,&'static str>{
    let method=match params.get("Quad Method"){None=>"SHORTEST_DIAGONAL".into(),Some(V::Text(s))=>s.to_uppercase().replace(' ',"_"),_=>return Err("invalid quad method")};
    let selected=|face|->Result<bool,&'static str>{match params.get("Selection"){
        None=>Ok(true),Some(V::Bool(v))=>Ok(*v),Some(V::Text(name))=>{
            let a=m.custom_attributes.iter().find(|a|a.name==*name&&a.domain=="FACE").ok_or("missing face selection")?;
            if let AttributeValues::Bool(v)=&a.values{v.get(face).copied().ok_or("short face selection")}else{Err("selection must be boolean")}
        },_=>Err("invalid face selection")}};
    let mut dst=Vec::new();let mut srcs=Vec::new();let mut loops=Vec::new();
    for (i,f) in m.faces.iter().enumerate(){
        if f.vertices.len()<3||f.vertices.iter().any(|&v|v as usize>=m.vertices.len()){return Err("invalid polygon")}
        let mut push=|corners:&[usize]|{
            dst.push(Face{vertices:corners.iter().map(|&j|f.vertices[j]).collect(),material_index:f.material_index,smooth:f.smooth});
            srcs.push(i);loops.extend_from_slice(corners);
        };
        if !selected(i)?||f.vertices.len()==3 {push(&(0..f.vertices.len()).collect::<Vec<_>>());continue}
        if f.vertices.len()!=4{
            let beauty=match params.get("N-gon Method"){None=>true,Some(V::Text(name))if name.eq_ignore_ascii_case("Beauty")=>true,Some(V::Text(name))if name.eq_ignore_ascii_case("Clip")||name.eq_ignore_ascii_case("Ear Clip")=>false,_=>return Err("unknown n-gon method")};
            let points=f.vertices.iter().map(|&i|Vec3::from_array(m.vertices[i as usize])).collect::<Vec<_>>();
            for indices in crate::w2_ngon::triangulate(&points,beauty)? {push(&indices);}
            continue;
        }
        let v:[Vec3;4]=std::array::from_fn(|j|Vec3::from_array(m.vertices[f.vertices[j] as usize]));
        let d02=v[0].distance_sq(v[2]);let d13=v[1].distance_sq(v[3]);
        let fixed=match method.as_str(){"FIXED"=>true,"FIXED_ALTERNATE"|"ALTERNATE"=>false,"SHORTEST_DIAGONAL"|"SHORT_EDGE"=>d02<d13,
            "LONGEST_DIAGONAL"|"LONG_EDGE"=>d02>d13,
            "BEAUTY"=>{
                let normal=(v[2]-v[0]).cross(v[3]-v[1]).normalize();
                let q=v.map(|x|x-normal*(normal.dot(x-v[0])));
                let score=|a:usize,b:usize,c:usize|{
                    let area=(q[b]-q[a]).cross(q[c]-q[a]).dot(normal);
                    if area<=1e-12{return f64::NEG_INFINITY}
                    area/(q[b].distance(q[a])+q[c].distance(q[b])+q[c].distance(q[a]))
                };
                score(0,1,2)+score(0,2,3)>score(0,1,3)+score(1,2,3)
            },_=>return Err("unknown quad method")};
        if fixed{push(&[0,1,2]);push(&[0,2,3]);}else{push(&[0,1,3]);push(&[1,2,3]);}
    }
    let mut out=Mesh::new(&m.name,m.vertices.clone(),dst);
    let canonical=|e:[u32;2]|if e[0]<=e[1]{e}else{[e[1],e[0]]};
    let mut keys:BTreeSet<_>=out.edges.iter().copied().map(canonical).collect();
    for &e in &m.edges{if e.iter().any(|&i|i as usize>=m.vertices.len()){return Err("invalid loose edge")};if keys.insert(canonical(e)){out.edges.push(e)}}
    let points:Vec<_>=(0..m.vertices.len()).collect();crate::attributes::transfer(m,&mut out,&points,&srcs,&loops).map_err(|_|"invalid polygon attributes")?;
    Ok(out)
}

pub(crate) fn triangulate_sockets(m:&Mesh,p:&BTreeMap<String,V>)->V{
    match tri(m,p){Ok(result)=>V::Geometry(result),Err(e)=>V::InvalidInput(e.into())}
}

