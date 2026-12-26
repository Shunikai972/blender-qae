//! Mesh-domain kernels with explicit field evaluation and source-index remapping.
use crate::{fields::mesh_fields::{Context, Domain, Expr, Value}, CatalogValue as V};
use aether_geometry::{AttributeValues as A, CustomAttribute, Face, Mesh};
use std::collections::BTreeMap;

type P = BTreeMap<String,V>;
type R<T> = Result<T,&'static str>;
fn text<'a>(p:&'a P,key:&str,d:&'a str)->R<&'a str> {
    match p.get(key){None=>Ok(d),Some(V::Text(s))=>Ok(s),_=>Err("expected string socket")}
}
fn input<'a>(p:&'a P)->R<&'a Mesh>{
    match p.get("Geometry").or_else(||p.get("Mesh")){Some(V::Geometry(m))=>Ok(m),_=>Err("mesh input required")}
}
fn domain(p:&P,d:Domain)->R<Domain>{
    let d=match p.get("Domain"){Some(V::Text(s))=>Domain::parse(s).ok_or("invalid domain")?,None=>d,_=>return Err("invalid domain")};
    match d {Domain::Point|Domain::Edge|Domain::Face|Domain::Corner=>Ok(d),_=>Err("mesh domain required")}
}
fn dname(d:Domain)->&'static str{match d{Domain::Point=>"POINT",Domain::Edge=>"EDGE",Domain::Face=>"FACE",Domain::Corner=>"CORNER",_=>unreachable!()}}
fn n(m:&Mesh,d:Domain)->usize{match d{Domain::Point=>m.vertices.len(),Domain::Face=>m.faces.len(),Domain::Edge=>m.edges.len(),Domain::Corner=>m.faces.iter().map(|f|f.vertices.len()).sum(),_=>0}}
pub(crate) fn expr(v:Option<&V>,ty:Value,default:Value)->R<Expr>{
    let constant=|v|Ok(Expr::Constant(v));
    match v{
        None=>constant(default),
        Some(V::Bool(v))=>constant(Value::Bool(*v)),
        Some(V::Int(v))=>constant(Value::Int(i32::try_from(*v).map_err(|_|"integer socket overflow")?)),
        Some(V::Float(v)) if v.is_finite()=>constant(Value::Float(*v as f32)),
        Some(V::Vec3(v)) if v.iter().all(|v|v.is_finite())=>constant(Value::Vector(v.map(|v|v as f32))),
        Some(V::Text(v))=>Ok(match v.as_str(){"Index"=>Expr::Index,"Position"=>Expr::Position,"Normal"=>Expr::Normal,"ID"=>Expr::Id,_=>Expr::NamedTyped(v.clone(),ty)}),
        _=>Err("invalid field"),
    }.map(|e|Expr::Cast(Box::new(e),ty))
}
pub(crate) fn mask(m:&Mesh,d:Domain,p:&P)->R<Vec<bool>>{
    let ctx=Context::new(m).ok_or("invalid mesh")?;
    let field=expr(p.get("Selection"),Value::Bool(false),Value::Bool(true))?;
    ctx.evaluate(&field,d).ok_or("invalid selection field")?.values.into_iter().map(|v|if let Value::Bool(v)=v{Ok(v)}else{Err("selection not boolean")}).collect()
}
fn proto(v:&A)->Value{match v{A::Bool(_)=>Value::Bool(false),A::Int(_)=>Value::Int(0),A::Float(_)=>Value::Float(0.),A::Vec3(_)=>Value::Vector([0.;3])}}
fn attr(v:&A)->Vec<Value>{match v{A::Bool(v)=>v.iter().copied().map(Value::Bool).collect(),A::Int(v)=>v.iter().copied().map(Value::Int).collect(),A::Float(v)=>v.iter().copied().map(Value::Float).collect(),A::Vec3(v)=>v.iter().copied().map(Value::Vector).collect()}}
fn encode(ty:Value,v:Vec<Value>)->R<A>{
    macro_rules! conv{($t:ident,$f:ident)=>{A::$t(v.into_iter().map(|x|if let Value::$f(y)=x{Ok(y)}else{Err("attribute type mismatch")}).collect::<R<Vec<_>>>()?)}}
    Ok(match ty{Value::Float(_)=>conv!(Float,Float),Value::Int(_)=>conv!(Int,Int),Value::Bool(_)=>conv!(Bool,Bool),Value::Vector(_)=>conv!(Vec3,Vector)})
}
fn ekey(a:u32,b:u32)->[u32;2]{[a.min(b),a.max(b)]}

fn subset(m:&Mesh, d:Domain, keep: &[bool], mode:&str, constant:bool)->R<Mesh>{
    if keep.len()!=n(m,d)||!matches!(d,Domain::Point|Domain::Edge|Domain::Face){return Err("invalid mesh selection domain or length")}
    if !matches!(mode,"ALL"|"EDGE_FACE"|"ONLY_FACE"){return Err("unknown deletion mode")}
    if keep.iter().all(|&b|b){return Ok(m.clone());}
    if constant && !keep.iter().any(|&b|b) && mode=="ALL"{return Ok(Mesh::new(&m.name,vec![],vec![]));}
    let lookup:BTreeMap<_,_>=m.edges.iter().enumerate().map(|(i,&[a,b])|(ekey(a,b),i)).collect();
    let face_edges=m.faces.iter().map(|f|f.vertices.iter().zip(f.vertices.iter().cycle().skip(1)).map(|(&a,&b)|lookup.get(&ekey(a,b)).copied().ok_or("missing mesh edge")).collect::<R<Vec<_>>>()).collect::<R<Vec<_>>>()?;
    let mut vp=vec![false;m.vertices.len()];let mut ep=vec![false;m.edges.len()];
    let fp:Vec<bool>=match d {
        Domain::Point=>{vp.copy_from_slice(keep);for(i,&[a,b])in m.edges.iter().enumerate(){ep[i]=keep[a as usize]&&keep[b as usize];}
            m.faces.iter().map(|f|f.vertices.iter().all(|&j|vp[j as usize])).collect()}
        Domain::Edge=>{ep.copy_from_slice(keep);for(i,&[a,b])in m.edges.iter().enumerate(){if ep[i]{vp[a as usize]=true;vp[b as usize]=true;}}
            face_edges.iter().map(|es|es.iter().all(|&i|ep[i])).collect()}
        Domain::Face=>{
            for (i,f) in m.faces.iter().enumerate(){if keep[i]{for &v in &f.vertices {vp[v as usize]=true;}for &e in &face_edges[i]{ep[e]=true;}}}
            keep.to_vec()
        }
        _=>unreachable!(),
    };
    if mode!="ALL"{vp.fill(true);}if mode=="ONLY_FACE"{ep.fill(true);}
    let pts:Vec<_>=vp.iter().enumerate().filter_map(|(i,&b)|b.then_some(i)).collect();
    let faces:Vec<_>=fp.iter().enumerate().filter_map(|(i,&b)|b.then_some(i)).collect();
    let mut remap=vec![u32::MAX;vp.len()];for(i,&j)in pts.iter().enumerate(){remap[j]=i as u32;}
    let mut corners=Vec::new();let polygons:Vec<_>=faces.iter().map(|&i|{let mut f=m.faces[i].clone();corners.extend(0..f.vertices.len());for v in &mut f.vertices{*v=remap[*v as usize];}f}).collect();
    let mut out=Mesh::new(&m.name,pts.iter().map(|&j|m.vertices[j]).collect(),polygons);
    out.edges=m.edges.iter().zip(ep).filter_map(|(&[a,b],yes)|yes.then_some([remap[a as usize],remap[b as usize]])).collect();
    crate::attributes::transfer(m,&mut out,&pts,&faces,&corners).map_err(|_|"attribute transfer failed")?;
    Ok(out)
}

// R10 additive draft, applies to R9 list_field only after proof and GO.
// Accept optional explicit source domain, adapt actual typed values on the same
// mesh using the A2 incidence kernel. NONE means no field source -> typed zeros.
fn list_field(m:&Mesh,d:Domain,p:&P,ty:Value)->R<Option<Vec<Value>>>{
    let Some(V::List{element,values})=p.get("Value")else{return Ok(None);};
    use crate::ListElementKind as K;
    let kind=match ty{Value::Bool(_)=>K::Bool,Value::Int(_)=>K::Int,Value::Float(_)=>K::Float,Value::Vector(_)=>K::Vec3};
    if *element!=kind||!p.contains_key("Domain"){return Err("explicit stored field list requires matching domain and element type");}
    crate::w2_lists::validate(*element,values)?;
    let source=match p.get("Value Domain"){
        None=>d,
        Some(V::Text(s))if s=="NONE"=>{
            if !values.is_empty(){return Err("absent field domain must have empty list");}
            return Ok(Some(vec![ty;n(m,d)]));
        }
        Some(V::Text(s))=>match Domain::parse(s){Some(v@ (Domain::Point|Domain::Edge|Domain::Face|Domain::Corner))=>v,_=>return Err("invalid source field domain")},
        _=>return Err("Value Domain requires explicit domain name")
    };
    if values.len()!=n(m,source){return Err("field list length does not match source domain");}
    let values=values.iter().map(|v|match v{
        V::Bool(x)=>Ok(Value::Bool(*x)),
        V::Int(x)=>Ok(Value::Int(i32::try_from(*x).map_err(|_|"int32 field value overflow")?)),
        V::Float(x)if (*x as f32).is_finite()=>Ok(Value::Float(*x as f32)),
        V::Vec3(x)if x.iter().all(|v|(*v as f32).is_finite())=>Ok(Value::Vector(x.map(|v|v as f32))),
        _=>Err("invalid explicit stored field list value")
    }).collect::<R<Vec<_>>>()?;
    if source==d{return Ok(Some(values));}
    let ctx=Context::new(m).ok_or("invalid field adaptation mesh")?;
    let data=crate::fields::mesh_fields::Data{prototype:ty,values};
    Ok(Some(ctx.adapt(source,d,data).ok_or("unsupported field domain adaptation")?.values))
}
fn store(m:&Mesh,p:&P)->R<Mesh>{
    let d=domain(p,Domain::Point)?;
    let name=text(p,"Name","attr")?;
    if name.is_empty(){return Ok(m.clone())}
    if name.starts_with('.')||matches!(name,"position"|"material_index"|"sharp_face"|"sharp_edge"|"radius"){return Err("built-in or anonymous attribute requires a dedicated kernel")}
    let value=p.get("Value");
    let ty=match text(p,"Data Type",match value{Some(V::Int(_))=>"INT",Some(V::Bool(_))=>"BOOLEAN",Some(V::Vec3(_))=>"FLOAT_VECTOR",_=>"FLOAT"})?{
        "FLOAT"=>Value::Float(0.),"INT"=>Value::Int(0),"BOOLEAN"=>Value::Bool(false),"FLOAT_VECTOR"=>Value::Vector([0.;3]),_=>return Err("unsupported attribute storage type")
    };
    let explicit=list_field(m,d,p,ty)?;
    if explicit.is_some()&&m.vertices.is_empty()&&m.edges.is_empty()&&m.faces.is_empty(){return Ok(m.clone());}
    let ctx=Context::new(m).ok_or("invalid mesh")?;
    let select=mask(m,d,p)?;
    let values=match explicit{Some(v)=>v,None=>ctx.evaluate(&expr(value,ty,ty)?,d).ok_or("invalid value field")?.values};
    let mut prior=ctx.evaluate(&Expr::NamedTyped(name.into(),ty),d).ok_or("invalid previous attribute")?.values;
    for ((slot,v),yes) in prior.iter_mut().zip(values).zip(select){if yes{*slot=v;}}
    let mut out=m.clone();out.custom_attributes.retain(|a|a.name!=name);
    out.custom_attributes.push(CustomAttribute{name:name.into(),domain:dname(d).into(),values:encode(ty,prior)?});
    Ok(out)
}

fn split_edges(m:&Mesh,p:&P)->R<Mesh>{
    let ctx=Context::new(m).ok_or("invalid mesh")?;let select=mask(m,Domain::Edge,p)?;
    if !select.iter().any(|&v|v){return Ok(m.clone());}
    let mut origin=Vec::new();let mut offset=vec![0];
    let emap:BTreeMap<_,_>=m.edges.iter().enumerate().map(|(i,&[a,b])|(ekey(a,b),i)).collect();
    let mut fans=vec![Vec::<(usize,usize)>::new();m.edges.len()];
    for f in &m.faces{
        let start=origin.len();
        for j in 0..f.vertices.len(){
            let k=(j+1)%f.vertices.len();let (a,b)=(f.vertices[j],f.vertices[k]);
            let i=*emap.get(&ekey(a,b)).ok_or("missing polygon edge")?;
            fans[i].push(if a<b{(start+j,start+k)}else{(start+k,start+j)});
            origin.push(a);
        }
        offset.push(origin.len());
    }
    let mut par:Vec<_>=(0..origin.len()).collect();
    fn root(p:&mut[usize],mut i:usize)->usize{
        while p[i]!=i {p[i]=p[p[i]];i=p[i];}i
    }
    for (i,fan) in fans.iter().enumerate(){
        if select[i]{continue;}
        if let Some(&(x,y))=fan.first(){
            for &(a,b) in fan.iter().skip(1){let (x,a,y,b)=(root(&mut par,x),root(&mut par,a),root(&mut par,y),root(&mut par,b));par[a]=x;par[b]=y;}
        }
    }
    let mut point_src:Vec<_>=(0..m.vertices.len()).collect();let mut by_root=BTreeMap::new();let mut initial=vec![false;m.vertices.len()];
    let mut vertex_groups=vec![Vec::<usize>::new();m.vertices.len()];
    for(i,&v)in origin.iter().enumerate(){let r=root(&mut par,i);let group=&mut vertex_groups[v as usize];if !group.contains(&r){group.push(r);}}
    for(v,group)in vertex_groups.iter().enumerate(){
        if let Some((&last,earlier))=group.split_last(){
            initial[v]=true;
            for &r in earlier{let j=point_src.len() as u32;point_src.push(v);by_root.insert(r,j);}
            by_root.insert(last,v as u32);
        }
    }
    let mapped:Vec<_>=(0..origin.len()).map(|i|by_root[&root(&mut par,i)]).collect();
    let mut faces=m.faces.clone();
    for (i,f) in faces.iter_mut().enumerate(){f.vertices.copy_from_slice(&mapped[offset[i]..offset[i+1]]);}
    let mut all_edges=BTreeMap::new();
    for (i,&e) in m.edges.iter().enumerate(){
        if fans[i].is_empty(){
            let mut out=e;
            for k in 0..2{
                if select[i]&&initial[e[k] as usize]{
                    out[k]=point_src.len() as u32;point_src.push(e[k] as usize);
                }
                initial[e[k] as usize]=true;
            }
            all_edges.insert(ekey(out[0],out[1]),out);
        }else{
            for &(a,b) in &fans[i]{
                let out=[mapped[a],mapped[b]];all_edges.insert(ekey(out[0],out[1]),out);
            }
        }
    }
    if point_src.len()>1_000_000||ctx.len(Domain::Corner)>1_000_000{return Err("split budget exceeded")}
    let mut result=Mesh::new("Split",point_src.iter().map(|&i|m.vertices[i]).collect(),faces);
    result.edges=all_edges.into_values().collect();
    let srcf=(0..m.faces.len()).collect::<Vec<_>>();let loops=m.faces.iter().flat_map(|f|0..f.vertices.len()).collect::<Vec<_>>();
    crate::attributes::transfer(m,&mut result,&point_src,&srcf,&loops).map_err(|_|"split attribute transfer")?;
    Ok(result)
}

fn duplicate(m:&Mesh,p:&P)->R<Mesh>{
    let d=domain(p,Domain::Point)?;
    if d==Domain::Corner{return Err("unsupported duplicate domain");}
    if m.custom_attributes.iter().any(|a|a.name=="id"){return Err("duplicate id remapping not yet supported");}
    let ctx=Context::new(m).ok_or("invalid mesh")?;
    let select=mask(m,d,p)?;
    let amounts=ctx.evaluate(&expr(p.get("Amount"),Value::Int(0),Value::Int(1))?,d).ok_or("invalid amount")?.values;
    let mut pts=vec![];let mut srcf=vec![];let mut loops=vec![];let mut edges=vec![];let mut faces=Vec::<Face>::new();let mut dupindex=vec![];
    for (i,(a,yes)) in amounts.into_iter().zip(select).enumerate(){
        let Value::Int(a)=a else{return Err("invalid amount")};
        if !yes{continue;}
        let a=a.max(0) as usize;
        let size=match d{Domain::Point=>1,Domain::Edge=>2,Domain::Face=>m.faces[i].vertices.len(),_=>unreachable!()};
        if a.checked_mul(size).and_then(|v|pts.len().checked_add(v)).is_none_or(|v|v>1_000_000){return Err("duplicate budget exceeded");}
        for j in 0..a{
            let base=pts.len() as u32;
            match d{
                Domain::Point=>pts.push(i),
                Domain::Edge=>{pts.extend(m.edges[i].map(|v|v as usize));edges.push([base,base+1]);}
                Domain::Face=>{
                    let f=&m.faces[i];let mut new=f.clone();
                    pts.extend(f.vertices.iter().map(|&v|v as usize));loops.extend(0..size);srcf.push(i);
                    new.vertices=(base..base+size as u32).collect();
                    faces.push(new);
                },
                _=>unreachable!()
            }
            dupindex.push(j as i32);
        }
    }
    let mut result=Mesh::new("Duplicated",pts.iter().map(|&j|m.vertices[j]).collect(),faces);
    if d==Domain::Edge{result.edges=edges;}
    crate::attributes::transfer(m,&mut result,&pts,&srcf,&loops).map_err(|_|"invalid duplicated attributes")?;
    result.custom_attributes.retain(|a|match d{Domain::Point=>a.domain=="POINT",Domain::Edge=>matches!(a.domain.as_str(),"POINT"|"EDGE"),Domain::Face=>true,_=>false});
    if let Some(V::Text(name))=p.get("Duplicate Index Name"){
        if name.is_empty()||result.custom_attributes.iter().any(|a|a.name==*name){return Err("duplicate index name conflict")}
        result.custom_attributes.push(CustomAttribute{name:name.clone(),domain:dname(d).into(),values:A::Int(dupindex)});
    }
    Ok(result)
}

pub(crate) fn join(parts:&[&Mesh])->R<Mesh>{
    let mut total=0usize;
    let mut layout=BTreeMap::<String,(Domain,Value)>::new();
    let mut materials=Vec::<String>::new();
    let dp=|d:Domain|match d{Domain::Corner=>4,Domain::Point=>3,Domain::Edge=>2,Domain::Face=>1,_=>0};
    let tp=|v:Value|match v{Value::Vector(_)=>4,Value::Float(_)=>3,Value::Int(_)=>2,Value::Bool(_)=>1};
    for m in parts{
        Context::new(m).ok_or("invalid input mesh")?;
        if !m.uv_layers.is_empty()||!m.vertex_colors.is_empty()||!m.shape_keys.is_empty()||!m.regions.is_empty()||!m.vertex_groups.is_empty(){return Err("join of separate metadata layers not yet supported")}
        total=total.saturating_add(m.vertices.len()).saturating_add(m.edges.len()).saturating_add(m.faces.len()).saturating_add(n(m,Domain::Corner));
        if total>1_000_000{return Err("join size budget exceeded")}
        for mat in &m.material_slots{if !materials.contains(mat){materials.push(mat.clone());}}
        for a in &m.custom_attributes{
            let d=Domain::parse(&a.domain).ok_or("invalid attribute domain")?;
            if !matches!(d,Domain::Point|Domain::Face|Domain::Edge|Domain::Corner)||attr(&a.values).len()!=n(m,d){return Err("attribute length/domain mismatch")}
            let t=proto(&a.values);let current=layout.entry(a.name.clone()).or_insert((d,t));
            if dp(d)>dp(current.0){current.0=d;}if tp(t)>tp(current.1){current.1=t;}
        }
    }
    if layout.len().saturating_mul(total)>8_000_000{return Err("join attribute budget exceeded")}
    let mut vertices=vec![];let mut edges=vec![];let mut faces=vec![];
    for m in parts{
        let base=vertices.len() as u32;vertices.extend_from_slice(&m.vertices);
        edges.extend(m.edges.iter().map(|e|e.map(|v|v+base)));
        for f in &m.faces{
            let mut f=f.clone();for i in &mut f.vertices{*i+=base;}
            if !m.material_slots.is_empty(){
                let name=m.material_slots.get(f.material_index as usize).ok_or("invalid material slot")?;
                f.material_index=materials.iter().position(|v|v==name).ok_or("unknown material slot")? as u32;
            }
            faces.push(f);
        }
    }
    let mut result=Mesh::new("Joined",vertices,faces);result.edges=edges;result.material_slots=materials;
    for (name,(d,ty)) in layout {
        let mut values=Vec::new();
        for m in parts{
            let ctx=Context::new(m).ok_or("invalid mesh")?;
            values.extend(ctx.evaluate(&Expr::NamedTyped(name.clone(),ty),d).ok_or("join field conversion failed")?.values);
        }
        result.custom_attributes.push(CustomAttribute{name,domain:dname(d).into(),values:encode(ty,values)?});
    }
    Ok(result)
}

pub(crate) fn route(id:&str,p:&P)->Option<V>{
    if id=="GeometryNodeJoinGeometry"{
        let parts:Vec<_>=p.iter().filter_map(|(k,v)|if k=="Geometry"||k.starts_with("Geometry_"){if let V::Geometry(m)=v{Some(m)}else{None}}else{None}).collect();
        return Some(join(&parts).map(V::Geometry).unwrap_or_else(|e|V::InvalidInput(e.into())));
    }
    let f=||->R<V>{
        let m=input(p)?;
        let d=domain(p,Domain::Point)?;
        match id{
            "GeometryNodeStoreNamedAttribute"=>Ok(V::Geometry(store(m,p)?)),
            "GeometryNodeDuplicateElements"=>Ok(V::Geometry(duplicate(m,p)?)),
            "GeometryNodeSplitEdges"=>Ok(V::Geometry(split_edges(m,p)?)),
            "GeometryNodeDeleteGeometry"|"GeometryNodeSeparateGeometry"=>{
                let invert=id=="GeometryNodeDeleteGeometry"||matches!(p.get("Inverted"),Some(V::Bool(true)))||matches!(p.get("Output"),Some(V::Text(s))if s=="Inverted");
                let mut keep=mask(m,d,p)?;if invert{for v in &mut keep{*v=!*v;}}
                let constant=!matches!(p.get("Selection"),Some(V::Text(_)));
                Ok(V::Geometry(subset(m,d,&keep,if id=="GeometryNodeDeleteGeometry"{text(p,"Mode","ALL")?}else{"ALL"},constant)?))
            }
            "GeometryNodeAttributeDomainSize"=>{
                let d=match text(p,"Output","")?{"Point Count"=>Domain::Point,"Edge Count"=>Domain::Edge,"Face Count"=>Domain::Face,"Face Corner Count"=>Domain::Corner,_=>d};
                Context::new(m).ok_or("invalid mesh")?;Ok(V::Int(n(m,d) as i64))
            }
            _=>Err("unrouted domain operation"),
        }
    };
    if id=="GeometryNodeDuplicateElements" && !p.contains_key("Domain"){return None;}
    if matches!(id,"GeometryNodeSplitEdges"|"GeometryNodeDuplicateElements"|"GeometryNodeDeleteGeometry"|"GeometryNodeSeparateGeometry"|"GeometryNodeStoreNamedAttribute"|"GeometryNodeAttributeDomainSize")&&p.get("Geometry").or_else(||p.get("Mesh")).is_some_and(|v|matches!(v,V::Geometry(_))){
        Some(f().unwrap_or_else(|e|V::InvalidInput(e.into())))
    }else{None}
}
