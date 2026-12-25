use crate::CatalogValue as V;
use aether_geometry::{AttributeValues as A,Face,Mesh};
use aether_math::{Mat4,Vec3};

pub(super) fn realize(m:&Mesh,locs:&[[f64;3]],rots:&[[f64;3]],scales:&[[f64;3]])->Result<Mesh,&'static str>{
    const LIMIT:usize=1_000_000;
    let n=locs.len();
    if rots.len()!=n||scales.len()!=n{return Err("instance transform cardinality")}
    let corners=m.faces.iter().try_fold(0usize,|x,f|x.checked_add(f.vertices.len())).ok_or("corner overflow")?;
    if [m.vertices.len(),m.faces.len(),m.edges.len(),corners].iter().any(|&v|v.checked_mul(n).is_none_or(|v|v>LIMIT))||n>LIMIT{return Err("realization budget exceeded")}
    let valid=|id:u32|(id as usize)<m.vertices.len();
    if m.faces.iter().any(|f|f.vertices.len()<3||!f.vertices.iter().copied().all(valid))||m.edges.iter().any(|e|!e.iter().copied().all(valid)){return Err("invalid instance prototype index")}
    if m.vertices.iter().chain(locs).chain(rots).chain(scales).flatten().any(|x|!x.is_finite()){return Err("non-finite instance geometry")}
    let mut pts=vec![];let mut faces=vec![];let mut edges=vec![];let mut point_src=vec![];let mut face_src=vec![];let mut loop_src=vec![];
    let mats:Vec<_>=(0..n).map(|i|Mat4::from_trs(Vec3::from_array(locs[i]),Vec3::from_array(rots[i]),Vec3::from_array(scales[i]))).collect();
    for mat in &mats{
        let base=pts.len() as u32;
        for (i,&v) in m.vertices.iter().enumerate(){pts.push(mat.transform_point(Vec3::from_array(v)).to_array());point_src.push(i);}
        for (i,f) in m.faces.iter().enumerate(){
            faces.push(Face{vertices:f.vertices.iter().map(|&j|base+j).collect(),material_index:f.material_index,smooth:f.smooth});
            face_src.push(i);loop_src.extend(0..f.vertices.len());
        }
        edges.extend(m.edges.iter().map(|&[a,b]|[base+a,base+b]));
    }
    if pts.iter().flatten().any(|v|!v.is_finite()){return Err("world position overflow")}
    let mut out=Mesh::new("Realized",pts,faces);out.edges=edges;
    crate::attributes::transfer(m,&mut out,&point_src,&face_src,&loop_src).map_err(|_|"invalid prototype attributes")?;
    for k in &mut out.shape_keys{for (v,i) in k.offsets.iter_mut().zip(0..){*v=mats[i/m.vertices.len()].transform_vector(Vec3::from_array(*v)).to_array();}}
    if let Some(a)=out.custom_attributes.iter_mut().find(|a|a.name=="id" && a.domain=="POINT"){
        if let A::Int(ids)=&mut a.values{for(i,v)in ids.iter_mut().enumerate(){
            let task=crate::sampling::hash_two(0,(i/m.vertices.len()) as u32);
            *v=crate::sampling::hash_two(task,*v as u32) as i32;
        }}
    }
    Ok(out)
}

pub(super) fn instance(points:Mesh,instance:Mesh,params:&std::collections::BTreeMap<String,V>)->Result<V,&'static str>{
    if points.vertices.len()>1_000_000{return Err("instance budget exceeded")}
    let attr=|name:&str|points.custom_attributes.iter().find(|a|a.name==name&&a.domain=="POINT").map(|a|&a.values);
    let vec_at=|key:&str,i:usize,default:[f64;3]|->Result<[f64;3],&'static str>{
        let v=match params.get(key){
            None=>default,Some(V::Vec3(v))=>*v,
            Some(V::Text(name))=>match attr(name){Some(A::Vec3(v))=>v.get(i).ok_or("short vector field")?.map(f64::from),_=>return Err("missing vector field")},
            _=>return Err("expected vector or named point field")
        };v.iter().all(|v|v.is_finite()).then_some(v).ok_or("non-finite transform")
    };
    let mut locs=vec![];let mut rots=vec![];let mut scs=vec![];
    for(i,p)in points.vertices.iter().enumerate(){
        let select=match params.get("Selection"){None=>true,Some(V::Bool(v))=>*v,Some(V::Text(name))=>match attr(name){
            Some(A::Bool(v))=>*v.get(i).ok_or("short selection")?,_=>return Err("missing bool point field")
        },_=>return Err("invalid instance selection")};
        if select{locs.push(*p);rots.push(vec_at("Rotation",i,[0.;3])?);scs.push(vec_at("Scale",i,[1.;3])?);}
    }
    Ok(V::Instances{mesh:instance,locations:locs,rotations:rots,scales:scs})
}

pub(super) fn prototype(input:Option<&V>)->Result<Mesh,&'static str>{
    match input{
        Some(V::Geometry(m))=>Ok(m.clone()),
        Some(V::Instances{mesh,locations,rotations,scales})=>{
            // A flat prototype variant cannot encode an ID path across multiple
            // levels. Do not silently flatten IDs in the wrong order.
            if mesh.custom_attributes.iter().any(|a|a.name=="id"){return Err("nested instance ID paths not represented")}
            realize(mesh,locations,rotations,scales)
        },
        None=>Ok(Mesh::create_box("Inst",[0.5;3])),_=>Err("invalid instance source")
    }
}

