//! FBX polygon-corner layers. Never collapse a UV seam or split normal onto a vertex.
use super::{write_node,FbxProp as P};
use aether_geometry::{Mesh,AttributeValues};
use aether_core::AetherError;
pub(super) fn normals(m:&Mesh)->Option<&Vec<[f32;3]>>{
    m.custom_attributes.iter().find_map(|a|match &a.values{
        AttributeValues::Vec3(v) if a.name=="fbx_corner_normals"&&a.domain=="CORNER"=>Some(v),_=>None})
}
pub(super) fn validate(m:&Mesh)->Result<(),AetherError>{
    let n:usize=m.faces.iter().map(|f|f.vertices.len()).sum();
    let ok=m.uv_layers.iter().all(|l|l.face_corner_uvs.len()==m.faces.len()&&l.face_corner_uvs.iter().zip(&m.faces).all(|(r,f)|r.len()==f.vertices.len()&&r.iter().flatten().all(|x|x.is_finite())))
        &&m.vertex_colors.values().all(|v|v.len()==m.vertices.len()&&v.iter().flatten().all(|x|x.is_finite()))
        &&normals(m).map_or(true,|v|v.len()==n&&v.iter().all(|p|p.iter().all(|x|x.is_finite())&&(p.iter().map(|x|x*x).sum::<f32>()-1.).abs()<1e-4));
    if ok{Ok(())}else{Err(AetherError::InvalidInput("FBX UV, colour or custom corner-normal cardinality".into()))}
}
fn direct(o:&mut Vec<u8>,kind:&str,id:usize,name:&str,map:&str,key:&str,v:&[f64]){
    write_node(o,kind,&[P::I32(id as i32)],true,|l|{
        write_node(l,"Version",&[P::I32(101)],false,|_|{});
        write_node(l,"Name",&[P::Str(name)],false,|_|{});
        write_node(l,"MappingInformationType",&[P::Str(map)],false,|_|{});
        write_node(l,"ReferenceInformationType",&[P::Str("Direct")],false,|_|{});
        write_node(l,key,&[P::F64Arr(v)],false,|_|{});
    });
}
pub(super) fn write(o:&mut Vec<u8>,m:&Mesh){
    let mut layers=Vec::<Vec<(&str,usize)>>::new();
    let mut entry=|slot:usize,kind:&'static str|{if slot>=layers.len(){layers.resize(slot+1,vec![]);}layers[slot].push((kind,slot));};
    if !m.material_slots.is_empty(){entry(0,"LayerElementMaterial");}
    for (i,u) in m.uv_layers.iter().enumerate(){entry(i,"LayerElementUV");direct(o,"LayerElementUV",i,&u.name,"ByPolygonVertex","UV",
        &u.face_corner_uvs.iter().flatten().flatten().map(|&v|f64::from(v)).collect::<Vec<_>>());}
    for (i,(name,c)) in m.vertex_colors.iter().enumerate(){entry(i,"LayerElementColor");direct(o,"LayerElementColor",i,name,"ByVertice","Colors",
        &c.iter().flat_map(|x|x.iter().enumerate().map(|(i,&v)|{let v=f64::from(v).clamp(0.,1.);if i==3{v}else if v<=0.0031308{12.92*v}else{1.055*v.powf(1./2.4)-0.055}})).collect::<Vec<_>>());}
    if let Some(v)=normals(m){entry(0,"LayerElementNormal");direct(o,"LayerElementNormal",0,"CustomNormals","ByPolygonVertex","Normals",
        &v.iter().flatten().map(|&x|f64::from(x)).collect::<Vec<_>>());}
    for (i,entries) in layers.into_iter().enumerate(){write_node(o,"Layer",&[P::I32(i as i32)],true,|l|{
        write_node(l,"Version",&[P::I32(100)],false,|_|{});
        for (kind,idx) in entries{write_node(l,"LayerElement",&[],true,|e|{
            write_node(e,"Type",&[P::Str(kind)],false,|_|{});
            write_node(e,"TypedIndex",&[P::I32(idx as i32)],false,|_|{});
        });}
    });}
}
