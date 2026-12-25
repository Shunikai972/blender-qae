//! Explicit curve-component field evaluation. A wire Mesh is accepted only
//! when the caller identifies it as curves, so mesh/point-cloud radius remains
//! the responsibility of the existing component-specific node paths.
use crate::{curve_eval::ranges, fields::mesh_fields::{Context,Domain,Expr,Value},CatalogValue as V};
use aether_geometry::{AttributeValues as A,CustomAttribute,Mesh};
use aether_math::Vec3;
use std::collections::BTreeMap;
type P=BTreeMap<String,V>;
type R<T>=Result<T,&'static str>;
fn text<'a>(p:&'a P,key:&str,default:&'a str)->R<&'a str>{match p.get(key){None=>Ok(default),Some(V::Text(v))=>Ok(v),_=>Err("invalid text input")}}
fn int(p:&P,key:&str,default:i64)->R<i64>{match p.get(key){None=>Ok(default),Some(V::Int(v))=>Ok(*v),_=>Err("invalid integer input")}}
fn preferred(m:&Mesh,i:usize,key:&str,default:i32)->R<i32>{
    match m.custom_attributes.iter().find(|a|a.name==key&&a.domain=="CURVE").map(|a|&a.values){
        None=>Ok(default),Some(A::Int(v))=>v.get(i).or_else(||if v.len()==1{v.first()}else{None}).copied().ok_or("short spline attribute"),_=>Err("invalid spline metadata"),
    }
}
fn field(v:Option<&V>,ty:Value,default:Value)->R<Expr>{
    let e=match v{
        None=>Expr::Constant(default),
        Some(V::Bool(v))=>Expr::Constant(Value::Bool(*v)),
        Some(V::Int(v))=>Expr::Constant(Value::Int(i32::try_from(*v).map_err(|_|"integer field overflow")?)),
        Some(V::Float(v))if v.is_finite()=>Expr::Constant(Value::Float(*v as f32)),
        Some(V::Text(v))if v=="Index"=>Expr::Index,
        Some(V::Text(v))=>Expr::NamedTyped(v.clone(),ty),
        _=>return Err("invalid curve field"),
    };Ok(Expr::Cast(Box::new(e),ty))
}
fn eval_field(m:&Mesh,d:Domain,p:&P,key:&str,ty:Value,default:Value)->R<Vec<Value>>{
    Context::curves(m).ok_or("invalid curve component")?.evaluate(&field(p.get(key),ty,default)?,d).ok_or("invalid curve field").map(|v|v.values)
}
fn attr_f(m:&Mesh,name:&str,default:f32)->R<Vec<f32>>{
    match m.custom_attributes.iter().find(|a|a.name==name).map(|a|(&a.domain,&a.values)){
        None=>Ok(vec![default;m.vertices.len()]),
        Some((d,A::Float(v))) if d=="POINT"&&v.len()==m.vertices.len()&&v.iter().all(|v|v.is_finite())=>Ok(v.clone()),
        _=>Err("invalid curve float attribute"),
    }
}
fn put(m:&mut Mesh,name:&str,domain:&str,values:A){
    m.custom_attributes.retain(|a|a.name!=name);
    m.custom_attributes.push(CustomAttribute{name:name.into(),domain:domain.into(),values});
}
fn poly_lengths(points:&[[f64;3]],cyclic:bool)->R<(Vec<f64>,f64)>{
    if points.is_empty(){return Ok((Vec::new(),0.))}
    let mut dist=vec![0.];let mut len=0.;
    let delta=|a:&[f64;3],b:&[f64;3]|Vec3::from_array(*a).distance(Vec3::from_array(*b));
    for q in points.windows(2){len+=delta(&q[0],&q[1]);dist.push(len);}
    if cyclic&&points.len()>1{len+=delta(points.last().unwrap(),&points[0]);}
    if !len.is_finite(){return Err("non-finite curve length")}
    Ok((dist,len))
}
fn curve_piece(m:&Mesh,range:&std::ops::Range<usize>,i:usize,cyclic:bool)->R<Mesh>{
    let mut piece=Mesh::new("spline",m.vertices[range.clone()].to_vec(),vec![]);
    let size=range.len();
    piece.edges=(1..size as u32).map(|v|[v-1,v]).collect();
    if cyclic&&size>2{piece.edges.push([size as u32-1,0]);}
    for a in &m.custom_attributes{
        let v=match &a.values{
            A::Float(v)if a.domain=="POINT"=>A::Float(v.get(range.clone()).ok_or("short point float field")?.to_vec()),
            A::Vec3(v)if a.domain=="POINT"=>A::Vec3(v.get(range.clone()).ok_or("short point vector field")?.to_vec()),
            A::Int(v)if a.domain=="POINT"=>A::Int(v.get(range.clone()).ok_or("short point int field")?.to_vec()),
            A::Bool(v)if a.domain=="POINT"=>A::Bool(v.get(range.clone()).ok_or("short point bool field")?.to_vec()),
            A::Int(v)if a.domain=="CURVE"=>A::Int(vec![*v.get(i).or_else(||if v.len()==1{v.first()}else{None}).ok_or("short spline setting")?]),
            A::Float(v)if a.domain=="KNOT"&&ranges(m).len()==1=>A::Float(v.clone()),
            _=>continue
        };
        put(&mut piece,&a.name,&a.domain,v);
    }
    Ok(piece)
}
fn lengths(m:&Mesh,i:usize,r:&std::ops::Range<usize>,cyclic:bool)->R<(Vec<f64>,f64,f64,Vec<[f64;3]>,Vec<usize>)>{
    let ty=preferred(m,i,"curve_type",0)?;
    let control=&m.vertices[r.clone()];
    let piece=curve_piece(m,r,i,cyclic)?;
    let evaluated=crate::evaluate_spline(&piece).ok_or("curve evaluation failed")?;
    let (dist,total)=poly_lengths(&evaluated.vertices,cyclic)?;
    let mut offsets=vec![];
    if ty==0||ty==2||control.len()<2{offsets.extend(0..control.len());}
    else{
        let step=preferred(m,i,"resolution",12)?.clamp(1,1024) as usize;
        let htype=|name:&str,index:usize|match m.custom_attributes.iter().find(|a|a.name==name).map(|a|&a.values){Some(A::Int(v))=>v.get(r.start+index).copied().unwrap_or(0),_=>0};
        let mut off=0;
        for v in 0..control.len(){
            offsets.push(off);
            off+=if ty==1&&htype("handle_type_right",v)==2&&htype("handle_type_left",(v+1)%control.len())==2{1}else{step};
        }
    }
    let (values,param_total)=if ty==2{poly_lengths(control,cyclic)?}else{(offsets.iter().map(|&i|dist.get(i).copied().ok_or("missing control offset")).collect::<R<Vec<_>>>()?,total)};
    let tangent_points=if ty==2{control.to_vec()}else{evaluated.vertices};
    Ok((values,param_total,total,tangent_points,offsets))
}
fn curve_eval(id:&str,m:&Mesh,p:&P)->R<V>{
    let runs=ranges(m);
    if runs.is_empty(){return Err("empty curve")}
    Context::curves(m).ok_or("invalid curve")?;
    let idx=int(p,"Index",0)?;
    let cx=text(p,"Context Domain","POINT")?;
    let point_idx=int(p,"Point Index",idx)?;
    let curve_idx=if cx=="CURVE"{idx}else if idx>=0{
        runs.iter().position(|(r,_)|r.contains(&(idx as usize))).map(|i|i as i64).unwrap_or(-1)
    }else{-1};
    let selected_curve=|i:i64|->R<(usize,&std::ops::Range<usize>,bool)>{
        let i=usize::try_from(i).map_err(|_|"invalid curve index")?;
        let (r,c)=runs.get(i).ok_or("curve index out of bounds")?;Ok((i,r,*c))
    };
    let choose_point=|x:i64|->Option<(usize,&std::ops::Range<usize>,bool)>{
        if x<0{return None}
        runs.iter().enumerate().find(|(_, (r,_))|r.contains(&(x as usize))).map(|(i,(r,c))|(i,r,*c))
    };
    let selected=text(p,"Output","")?;
    match id{
        "GeometryNodeSetCurveRadius"|"GeometryNodeSetCurveTilt"=>{
            let (name,socket,default,prior)=if id.ends_with("Radius"){("radius","Radius",0.005,1.)}else{("tilt","Tilt",0.,0.)};
            let mut values=attr_f(m,name,prior)?;
            let yes=eval_field(m,Domain::Point,p,"Selection",Value::Bool(false),Value::Bool(true))?;
            let update=eval_field(m,Domain::Point,p,socket,Value::Float(0.),Value::Float(default))?;
            for ((x,y),b)in values.iter_mut().zip(update).zip(yes){if b==Value::Bool(true){let Value::Float(v)=y else{return Err("invalid curve float")};*x=v;}}
            let mut result=m.clone();put(&mut result,name,"POINT",A::Float(values));Ok(V::Geometry(result))
        }
        "GeometryNodeSetSplineResolution"|"GeometryNodeSetSplineCyclic"=>{
            let res=id.ends_with("Resolution");let mut out=m.clone();
            let sel=eval_field(m,Domain::Curve,p,"Selection",Value::Bool(false),Value::Bool(true))?;
            if res{
                let update=eval_field(m,Domain::Curve,p,"Resolution",Value::Int(0),Value::Int(12))?;
                let vals=(0..runs.len()).map(|i|if sel[i]==Value::Bool(true){if let Value::Int(v)=update[i]{Ok(v.clamp(1,1024))}else{Err("invalid resolution")}}else{preferred(m,i,"resolution",12)}).collect::<R<Vec<_>>>()?;
                put(&mut out,"resolution","CURVE",A::Int(vals));
            }else{
                let update=eval_field(m,Domain::Curve,p,"Cyclic",Value::Bool(false),Value::Bool(false))?;
                out.edges.clear();
                for(i,(r,c))in runs.iter().enumerate(){
                    let state=if sel[i]==Value::Bool(true){update[i]==Value::Bool(true)}else{*c};
                    out.edges.extend((r.start+1..r.end).map(|j|[(j-1)as u32,j as u32]));if state&&r.len()>2{out.edges.push([r.end as u32-1,r.start as u32]);}
                }
            }Ok(V::Geometry(out))
        }
        "GeometryNodeInputRadius"|"GeometryNodeInputCurveTilt"=>{
            if idx<0||cx!="POINT"{return Err("point context required")}
            let (name,default)=if id.ends_with("Radius"){("radius",1.)}else{("tilt",0.)};
            let a=attr_f(m,name,default)?;Ok(V::Float(*a.get(idx as usize).ok_or("invalid point index")? as f64))
        }
        "GeometryNodeCurveOfPoint"=>{
            let Some((i,r,_))=choose_point(point_idx)else{return Ok(V::Int(0))};
            Ok(V::Int(if selected=="Index in Curve"{point_idx-r.start as i64}else{i as i64}))
        }
        "GeometryNodePointsOfCurve"=>{
            let index=int(p,"Curve Index",idx)?;
            let Ok((_,r,_))=selected_curve(index)else{return Ok(V::Int(0))};
            if selected=="Total"||selected==""{return Ok(V::Int(r.len() as i64))}
            if selected!="Point Index"{return Err("unknown points-of-curve output")}
            let sort=int(p,"Sort Index",0)?.rem_euclid(r.len() as i64) as usize;
            let mut points:Vec<_>=r.clone().collect();
            if p.contains_key("Weights"){
                let values=eval_field(m,Domain::Point,p,"Weights",Value::Float(0.),Value::Float(0.))?;
                points.sort_by(|&a,&b|if let (Value::Float(x),Value::Float(y))=(values[a],values[b]){x.total_cmp(&y).then(a.cmp(&b))}else{a.cmp(&b)});
            }Ok(V::Int(points[sort]as i64))
        }
        "GeometryNodeOffsetPointInCurve"=>{
            let point=point_idx.clamp(0,m.vertices.len() as i64-1);
            let (_,r,c)=choose_point(point).ok_or("point index")?;
            let offset=int(p,"Offset",0)?;let shifted=point.saturating_add(offset);
            if selected=="Is Valid Offset"{return Ok(V::Bool(choose_point(point_idx).is_some()&&(c||(shifted>=r.start as i64&&shifted<r.end as i64))))}
            let res=if c{r.start as i64+shifted.saturating_sub(r.start as i64).rem_euclid(r.len()as i64)}else{shifted.clamp(0,m.vertices.len()as i64-1)};Ok(V::Int(res))
        }
        "GeometryNodeInputSplineResolution"=>{let (i,_,_)=selected_curve(curve_idx)?;Ok(V::Int(preferred(m,i,"resolution",12)?as i64))}
        "GeometryNodeInputSplineCyclic"=>{let (_,_,c)=selected_curve(curve_idx)?;Ok(V::Bool(c))}
        "GeometryNodeCurveEndpointSelection"=>{
            let (_,r,_)=selected_curve(curve_idx)?;
            let start=int(p,"Start Size",1)?.max(0)as usize;let end=int(p,"End Size",1)?.max(0)as usize;
            if cx!="POINT"{return Err("endpoint selection requires point context")}let j=idx as usize-r.start;Ok(V::Bool(j<start||r.len()-j<=end))
        }
        "GeometryNodeSplineLength"=>{
            let(i,r,c)=selected_curve(curve_idx)?;
            if selected=="Point Count"{return Ok(V::Int(r.len()as i64))}
            Ok(V::Float(lengths(m,i,r,c)?.2))
        }
        "GeometryNodeSplineParameter"=>{
            let (i,r,c)=selected_curve(curve_idx)?;
            if cx=="CURVE"{
                let mut all=0.;let mut before=0.;for(j,(r,c))in runs.iter().enumerate(){if j==i{before=all;}all+=lengths(m,j,r,*c)?.2;}
                return Ok(if selected=="Length"{V::Float(before)}else{V::Float(if all>0.{before/all}else{i as f64/(runs.len().saturating_sub(1).max(1)as f64)})});
            }
            let j=idx as usize-r.start;if selected=="Index"{return Ok(V::Int(j as i64))}
            let (dist,total,_,_,_)=lengths(m,i,r,c)?;let len=dist[j];
            Ok(V::Float(if selected=="Length"{len}else if total>0.{len/total}else{j as f64/r.len().saturating_sub(1).max(1)as f64}))
        }
        "GeometryNodeInputTangent"=>{
            if cx!="POINT"{return Err("tangent requires point context")}let(i,r,c)=selected_curve(curve_idx)?;let(_,_,_,positions,offsets)=lengths(m,i,r,c)?;
            let positions:Vec<_>=positions.into_iter().map(Vec3::from_array).collect();
            let (t,_)=crate::catalog_geom::sweep_frames(&positions,c);
            Ok(V::Vec3(t[offsets[idx as usize-r.start]].to_array()))
        }
        _=>Err("unrouted curve node")
    }
}
pub(crate) fn route(id:&str,p:&P)->Option<V>{
    if !matches!(id,"GeometryNodeSetCurveRadius"|"GeometryNodeSetCurveTilt"|"GeometryNodeSetSplineResolution"|"GeometryNodeSetSplineCyclic"|"GeometryNodeInputRadius"|"GeometryNodeInputCurveTilt"|"GeometryNodeCurveOfPoint"|"GeometryNodePointsOfCurve"|"GeometryNodeOffsetPointInCurve"|"GeometryNodeInputSplineResolution"|"GeometryNodeInputSplineCyclic"|"GeometryNodeCurveEndpointSelection"|"GeometryNodeSplineLength"|"GeometryNodeSplineParameter"|"GeometryNodeInputTangent"){return None}
    let source=p.get("Curve").or_else(||p.get("Curves")).or_else(||if matches!(p.get("Component"),Some(V::Text(s))if s=="CURVE"){p.get("Geometry")}else{None})?;
    let V::Geometry(m)=source else{return Some(V::InvalidInput("curve geometry expected".into()));};
    Some(curve_eval(id,m,p).unwrap_or_else(|e|V::InvalidInput(e.into())))
}
