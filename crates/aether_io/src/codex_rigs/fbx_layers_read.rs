use super::{find_child,Node,Val,AetherError,Mesh};
use aether_geometry::{UvLayer,CustomAttribute,AttributeValues};
fn bad()->AetherError{AetherError::ParseError("Invalid FBX corner-layer mapping, index or payload".into())}
fn first<'a>(n:&'a Node,s:&str)->Option<&'a Val>{find_child(n,s)?.props.first()}
fn word<'a>(n:&'a Node,k:&str)->Option<&'a str>{first(n,k)?.as_str()}
fn raw<const N:usize>(n:&Node,key:&str)->Result<Vec<[f32;N]>,AetherError>{
    match first(n,key){
        Some(Val::F64Arr(v)) if v.len()%N==0 && v.iter().all(|&x|(x as f32).is_finite())=>Ok(v.chunks_exact(N).map(|p|std::array::from_fn(|i|p[i] as f32)).collect()),
        Some(Val::F32Arr(v)) if v.len()%N==0 && v.iter().all(|x|x.is_finite())=>Ok(v.chunks_exact(N).map(|p|p.try_into().unwrap()).collect()),
        _=>Err(bad())
    }
}
fn corners<const N:usize>(m:&Mesh,n:&Node,v:&[[f32;N]],idx_key:&str)->Result<Vec<[f32;N]>,AetherError>{
    let map=word(n,"MappingInformationType").ok_or_else(bad)?;
    let idx=match word(n,"ReferenceInformationType"){
        Some("Direct")=>None, Some("IndexToDirect"|"Index")=>match first(n,idx_key){Some(Val::I32Arr(x))=>Some(x),_=>return Err(bad())},_=>return Err(bad())
    };
    let mut out=vec![];
    for (f,face) in m.faces.iter().enumerate(){for &vertex in &face.vertices{
        let mut i=match map{"ByPolygonVertex"=>out.len(),"ByVertice"|"ByVertex"=>vertex as usize,"ByPolygon"=>f,"AllSame"=>0,_=>return Err(bad())};
        if let Some(ix)=idx{i=usize::try_from(*ix.get(i).ok_or_else(bad)?).map_err(|_|bad())?;}
        out.push(*v.get(i).ok_or_else(bad)?);
    }}
    Ok(out)
}
pub(super) fn read(m:&mut Mesh,geometry:&Node)->Result<(),AetherError>{
    for n in &geometry.children {let label=word(n,"Name").unwrap_or("");
        match n.name.as_str(){
            "LayerElementUV"=>{
                let vs=corners(m,n,&raw::<2>(n,"UV")?,"UVIndex")?;let mut pos=0;
                let rows=m.faces.iter().map(|f|{let a=pos;pos+=f.vertices.len();vs[a..pos].to_vec()}).collect();
                m.uv_layers.push(UvLayer{name:label.into(),face_corner_uvs:rows});},
            "LayerElementNormal"=>{
                let vs=corners(m,n,&raw::<3>(n,"Normals")?,"NormalsIndex")?;
                m.custom_attributes.push(CustomAttribute{name:"fbx_corner_normals".into(),domain:"CORNER".into(),values:AttributeValues::Vec3(vs)});},
            "LayerElementColor"=>{
                // Blender's default FBX import uses byte sRGB corner colours, exposed by RNA as linear floats.
                let mut values=raw::<4>(n,"Colors")?;
                for rgba in &mut values{for (i,x) in rgba.iter_mut().enumerate(){let v=((*x).clamp(0.,1.)*255.).round()/255.;
                    *x=if i==3{v}else if v<=0.04045{v/12.92}else{((v+0.055)/1.055).powf(2.4)};}}
                if matches!(word(n,"MappingInformationType"),Some("ByVertice"|"ByVertex"))&&word(n,"ReferenceInformationType")==Some("Direct") {
                    if values.len()!=m.vertices.len(){return Err(bad());}m.vertex_colors.insert(label.to_owned(),values);
                }else{let vs=corners(m,n,&values,"ColorIndex")?;
                    let mut colors=vec![[0.;4];m.vertices.len()];let mut first=vec![true;colors.len()];let mut split=false;
                    for (&j,&c) in m.faces.iter().flat_map(|f|f.vertices.iter()).zip(&vs){
                        let j=j as usize;if !first[j]&&colors[j]!=c{split=true;}colors[j]=c;first[j]=false;
                    }
                    if split{m.custom_attributes.push(CustomAttribute{name:format!("fbx_color:{label}"),domain:"CORNER".into(),values:AttributeValues::Vec3(vs.iter().map(|p|[p[0],p[1],p[2]]).collect())});
                        m.custom_attributes.push(CustomAttribute{name:format!("fbx_alpha:{label}"),domain:"CORNER".into(),values:AttributeValues::Float(vs.iter().map(|p|p[3]).collect())});
                    }else{m.vertex_colors.insert(label.to_owned(),colors);}
                }
            },_=>{}
        }
    }
    Ok(())
}
