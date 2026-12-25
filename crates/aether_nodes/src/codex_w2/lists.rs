//! Typed lists, preserving empty elements and homogeneous element identity.
use crate::{CatalogValue as V,ListElementKind as K};
use std::collections::BTreeMap;
type P=BTreeMap<String,V>;
type R<T>=Result<T,&'static str>;
const MAX_ITEMS:usize=100_000;
pub(crate) fn validate(kind:K,values:&[V])->R<usize>{
    if values.len()>MAX_ITEMS{return Err("list item budget")}
    let mut cost=0usize;
    let mut menu_schema:Option<&[crate::MenuItem]>=None;
    for v in values{
        if !kind.accepts(v){return Err("list element type mismatch")}
        let n=match v{
            V::Int(v)if i32::try_from(*v).is_err()=>return Err("list int32 out of range"),
            V::Float(v)if !v.is_finite()=>return Err("non-finite list item"),
            V::Vec3(v)if v.iter().any(|v|!v.is_finite())=>return Err("non-finite list vector"),
            V::Vec2(v)if v.iter().any(|v|!v.is_finite())=>return Err("non-finite list vector2"),
            V::Vec4(v)if v.iter().any(|v|!v.is_finite())=>return Err("non-finite list vector4"),
            V::Menu{selected,items}=>{
                let cost=crate::w2_dynamics::validate_menu(*selected,items).map_err(|_|"invalid menu list item")?;
                if menu_schema.is_some_and(|s|s!=items.as_slice()){return Err("menu list schema conflict")}
                menu_schema=Some(items);cost
            },
            V::Quat(v)if v.iter().any(|v|!v.is_finite())=>return Err("non-finite list rotation"),
            V::Matrix4(v)if v.iter().any(|v|!v.is_finite())=>return Err("non-finite list matrix"),
            V::Color(v)if v.iter().any(|v|!v.is_finite())=>return Err("non-finite list color"),
            V::Text(v)=>{if v.contains('\0'){return Err("invalid string list item")}v.len().max(1)},
            V::Geometry(m)=>crate::zones::state::mesh_cost(m).map_err(|_|"invalid list geometry")?,
            _=>1,
        };
        cost=cost.checked_add(n).ok_or("list cost overflow")?;
        if cost>4_000_000{return Err("list value budget")}
    }
    Ok(cost.max(1))
}
fn list(kind:K,values:Vec<V>)->R<V>{validate(kind,&values)?;Ok(V::List{element:kind,values})}
fn text<'a>(p:&'a P,key:&str,d:&'a str)->R<&'a str>{
    match p.get(key){None=>Ok(d),Some(V::Text(v))if !v.contains('\0')&&v.len()<=1_000_000=>Ok(v),_=>Err("invalid text input")}
}
fn item_type(p:&P,v:Option<&V>)->R<K>{
    if let Some(V::Text(s))=p.get("Data Type"){
        return Ok(match s.as_str(){"INT"=>K::Int,"FLOAT"=>K::Float,"BOOLEAN"|"BOOL"=>K::Bool,"STRING"=>K::Text,"VECTOR"|"FLOAT_VECTOR"=>K::Vec3,"FLOAT2"|"VECTOR_2D"=>K::Vec2,"FLOAT4"|"VECTOR_4D"=>K::Vec4,"INT_VECTOR_2D"=>K::IntVec2,"INT_VECTOR"|"INT_VECTOR_3D"=>K::IntVec3,"MENU"=>K::Menu,"ROTATION"|"QUATERNION"=>K::Quat,"MATRIX"|"FLOAT4X4"=>K::Matrix4,"RGBA"|"FLOAT_COLOR"=>K::Color,"GEOMETRY"=>K::Geometry,_=>return Err("unsupported list item type")})
    }
    v.and_then(K::of).ok_or("list item type required")
}
fn selection(p:&P,n:usize)->R<Vec<bool>>{
    match p.get("Selection"){
        None=>Ok(vec![true;n]),Some(V::Bool(b))=>Ok(vec![*b;n]),
        Some(V::List{element:K::Bool,values})if values.len()>=n=>{
            values[..n].iter().map(|v|if let V::Bool(b)=v{Ok(*b)}else{Err("selection list type mismatch")}).collect()
        },
        _=>Err("invalid selection field or insufficient selection list length"),
    }
}
fn weights(p:&P,n:usize)->R<Vec<f32>>{
    match p.get("Sort Weight"){
        None=>Ok(vec![0.;n]),Some(V::Float(x))if x.is_finite()=>Ok(vec![*x as f32;n]),
        Some(V::List{element:K::Float,values})if values.len()==n=>values.iter().map(|v|if let V::Float(v)=v{if v.is_finite(){Ok(*v as f32)}else{Err("non-finite sort weight")}}else{Err("sort weight type mismatch")}).collect(),
        _=>Err("sort weight field/list invalid"),
    }
}
fn groups(p:&P,n:usize)->R<Vec<i64>>{
    match p.get("Group ID"){
        None=>Ok(vec![0;n]),Some(V::Int(x))=>Ok(vec![*x;n]),
        Some(V::List{element:K::Int,values})if values.len()==n=>values.iter().map(|v|if let V::Int(v)=v{Ok(*v)}else{Err("group ID type mismatch")}).collect(),
        _=>Err("invalid list group ID"),
    }
}
fn run(id:&str,p:&P)->R<V>{
    if id=="FunctionNodeSplitString"{
        let text=text(p,"String","")?;
        let sep=match p.get("Separator"){None=>"",Some(V::Text(v))if !v.contains('\0')=>v,_=>return Err("invalid separator")};
        if sep.is_empty(){return list(K::Text,vec![V::Text(text.into())])}
        let mut v=vec![];
        for s in text.split(sep){if v.len()>=MAX_ITEMS{return Err("split list budget")}v.push(V::Text(s.into()));}
        return list(K::Text,v);
    }
    if id=="GeometryNodeFieldToList"{
        let count=match p.get("Count"){None=>1,Some(V::Int(v))=>usize::try_from(*v).map_err(|_|"invalid list count")?,_=>return Err("list count must be integer")};
        if count>MAX_ITEMS{return Err("field-to-list count budget")}
        let output=text(p,"Output","Value")?;
        if p.get("Field").is_some_and(|v|matches!(v,V::Text(s)if s=="Index")){
            return list(K::Int,(0..count).map(|i|V::Int(i as i64)).collect())
        }
        let v=p.get(output).or_else(||p.get("Value")).ok_or("missing field value")?;
        let ty=item_type(p,Some(v))?;
        let unit=validate(ty,std::slice::from_ref(v))?;
        if unit.saturating_mul(count)>4_000_000{return Err("field-to-list value budget")}
        return list(ty,vec![v.clone();count]);
    }
    let Some(V::List{element,values})=p.get("List")else{return Err("typed list required")};
    validate(*element,values)?;
    let n=values.len();
    match id{
        "GeometryNodeListLength"=>Ok(V::Int(n as i64)),
        "GeometryNodeListGetItem"=>{
            let i=match p.get("Index"){None=>0,Some(V::Int(v))=>usize::try_from(*v).map_err(|_|"index out of range")?,_=>return Err("integer list index required")};
            values.get(i).cloned().ok_or("list index out of range")
        },
        "GeometryNodeFilterList"=>{
            let sel=selection(p,n)?;let inverse=text(p,"Output","Selection")?=="Inverted";
            list(*element,values.iter().zip(sel).filter_map(|(v,s)|(s!=inverse).then_some(v.clone())).collect())
        }
        "GeometryNodeSortList"=>{
            let sel=selection(p,n)?;let w=weights(p,n)?;let group=groups(p,n)?;
            let dst:Vec<_>=sel.iter().enumerate().filter_map(|(i,&s)|s.then_some(i)).collect();
            let mut rows:BTreeMap<i64,Vec<usize>>=BTreeMap::new();
            for&i in &dst{rows.entry(group[i]).or_default().push(i)}
            let mut src=Vec::new();
            for indexes in rows.values_mut(){
                indexes.sort_by(|&a,&b|w[a].total_cmp(&w[b]).then(a.cmp(&b)));
                src.extend(indexes.iter().copied());
            }
            let mut out=values.clone();
            for(&dst,source)in dst.iter().zip(src){out[dst]=values[source].clone()}
            list(*element,out)
        }
        _=>Err("unrouted typed list"),
    }
}
pub(crate) fn route(id:&str,p:&P)->Option<V>{
    let handled=matches!(id,"FunctionNodeSplitString"|"GeometryNodeFieldToList")||
        (matches!(id,"GeometryNodeListLength"|"GeometryNodeListGetItem"|"GeometryNodeSortList"|"GeometryNodeFilterList")&&matches!(p.get("List"),Some(V::List{..})));
    if !handled{return None}
    Some(run(id,p).unwrap_or_else(|e|V::InvalidInput(e.into())))
}
