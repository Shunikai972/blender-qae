//! Mesh Geometry Nodes with explicit typed fields and topological ancestry.
//! All/Connected merge differ intentionally: All chooses greedy seeds without
//! transitive chaining; Connected collapses source edges in order using the
//! updated cluster center. Attribute groups are recorded, not nearest-matched.
use crate::{fields::mesh_fields::{Context,Domain,Expr,Value},CatalogValue as V,ListElementKind as K};
use crate::w2_domains::{expr,mask};
use aether_geometry::{Mesh,AttributeValues as A,CustomAttribute};
use aether_geometry::edit_provenance::{Blend,DerivedFace,MeshAncestry,rebuild};
use std::collections::{BTreeMap,BTreeSet};
type P=BTreeMap<String,V>;
type R<T>=Result<T,String>;
type F3=[f32;3];
const MAX_CHECKS:usize=40_000_000;
pub(crate) fn input<'a>(p:&'a P,mesh_only:bool)->R<&'a Mesh>{
    let key=if mesh_only{"Mesh"}else{"Geometry"};
    match p.get(key).or_else(||p.get(if mesh_only{"Geometry"}else{"Mesh"})){
        Some(V::Geometry(m))=>{Context::new(m).ok_or("invalid mesh context")?;validate_attributes(m)?;Ok(m)},
        _=>Err("explicit mesh input required".into())
    }
}
fn validate_attributes(m:&Mesh)->R<()>{
    let corners=m.faces.iter().map(|f|f.vertices.len()).sum::<usize>();
    let mut names=BTreeSet::new();
    for a in &m.custom_attributes{
        if a.name.is_empty()||a.name.contains('\0')||!names.insert(&a.name){return Err("duplicate or invalid mesh attribute name".into());}
        let n=match a.domain.as_str(){"POINT"=>m.vertices.len(),"EDGE"=>m.edges.len(),"FACE"=>m.faces.len(),"CORNER"=>corners,_=>return Err("non-mesh attribute domain".into())};
        let valid=match &a.values{
            A::Float(v)=>v.len()==n&&v.iter().all(|x|x.is_finite()),
            A::Int(v)=>v.len()==n,A::Bool(v)=>v.len()==n,
            A::Vec3(v)=>v.len()==n&&v.iter().flatten().all(|x|x.is_finite())
        };
        if !valid{return Err("invalid mesh attribute length or nonfinite value".into());}
    }
    for u in &m.uv_layers{
        if u.face_corner_uvs.len()!=m.faces.len()||u.face_corner_uvs.iter().zip(&m.faces).any(|(row,f)|row.len()!=f.vertices.len()||row.iter().flatten().any(|v|!v.is_finite())){return Err("invalid UV domain".into());}
    }
    if m.vertex_colors.values().any(|v|v.len()!=m.vertices.len()||v.iter().flatten().any(|x|!x.is_finite()))||m.shape_keys.iter().any(|k|k.offsets.len()!=m.vertices.len()||k.offsets.iter().flatten().any(|x|!x.is_finite()))||m.vertex_groups.iter().any(|g|g.weights.iter().any(|&(i,w)|i as usize>=m.vertices.len()||!w.is_finite())){return Err("invalid point-attached mesh data".into());}
    Ok(())
}
fn f32_checked(x:f64)->R<f32>{let v=x as f32;if v.is_finite(){Ok(v)}else{Err("nonfinite geometry parameter".into())}}
pub(crate) fn v32(v:[f64;3])->R<F3>{Ok([f32_checked(v[0])?,f32_checked(v[1])?,f32_checked(v[2])?])}
fn sub(a:F3,b:F3)->F3{std::array::from_fn(|i|a[i]-b[i])}
fn dot(a:F3,b:F3)->f32{a[0]*b[0]+a[1]*b[1]+a[2]*b[2]}
fn cross(a:F3,b:F3)->F3{[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]]}
fn normal(v:F3,fallback:F3)->F3{
    let l=dot(v,v);
    if l>1e-35&&l.is_finite(){let a=l.sqrt().recip();v.map(|x|x*a)}else{fallback}
}
pub(crate) fn normals(m:&mut Mesh)->R<()>{
    let p=m.vertices.iter().map(|&v|v32(v)).collect::<R<Vec<_>>>()?;
    let mut v_acc=vec![[0.;3];p.len()];
    let mut face=Vec::with_capacity(m.faces.len());
    for f in &m.faces{
        if f.vertices.len()<3||f.vertices.iter().any(|&v|v as usize>=p.len()){return Err("invalid polygon normal context".into());}
        let at=|i:usize|p[f.vertices[i]as usize];
        let c=match f.vertices.len(){
            3=>cross(sub(at(0),at(1)),sub(at(1),at(2))),
            4=>cross(sub(at(0),at(2)),sub(at(1),at(3))),
            n=>{
                let mut a=[0.;3];let mut prev=at(n-1);
                for i in 0..n{let cur=at(i);a[0]+=(prev[1]-cur[1])*(prev[2]+cur[2]);a[1]+=(prev[2]-cur[2])*(prev[0]+cur[0]);a[2]+=(prev[0]-cur[0])*(prev[1]+cur[1]);prev=cur;}
                a
            }
        };
        let n=normal(c,[0.,0.,1.]);face.push(n.map(f64::from));
        for &v in &f.vertices{for j in 0..3{v_acc[v as usize][j]+=n[j];}}
    }
    m.face_normals=face;m.vertex_normals=v_acc.into_iter().map(|x|normal(x,[0.;3]).map(f64::from)).collect();
    Ok(())
}
pub(crate) fn select(m:&Mesh,domain:Domain,p:&P)->R<Vec<bool>>{
    if let Some(V::List{element,values})=p.get("Selection"){
        if *element!=K::Bool{return Err("selection list must have boolean element type".into());}
        crate::w2_lists::validate(*element,values).map_err(str::to_owned)?;
        let n=match domain{Domain::Point=>m.vertices.len(),Domain::Face=>m.faces.len(),Domain::Edge=>m.edges.len(),_=>return Err("unsupported mask domain".into())};
        if values.len()!=n{return Err("selection list size mismatch".into());}
        return values.iter().map(|x|if let V::Bool(v)=x{Ok(*v)}else{Err("selection list bool required".into())}).collect()
    }
    mask(m,domain,p).map_err(str::to_owned)
}
fn vector_field(ctx:&Context<'_>,v:Option<&V>,implicit_position:bool,n:usize)->R<Vec<F3>>{
    if let Some(V::List{element,values})=v{
        if *element!=K::Vec3{return Err("vector field list must have vector element type".into());}
        crate::w2_lists::validate(*element,values).map_err(str::to_owned)?;
        if values.len()!=n{return Err("vector field list size mismatch".into());}
        return values.iter().map(|x|if let V::Vec3(v)=x{v32(*v)}else{Err("vector field list value".into())}).collect();
    }
    let ty=Value::Vector([0.;3]);
    let e=if v.is_none()&&implicit_position{Expr::Position}else{expr(v,ty,ty).map_err(str::to_owned)?};
    let values=ctx.evaluate(&e,Domain::Point).ok_or("invalid point vector field")?.values;
    if values.len()!=n{return Err("point vector field length mismatch".into());}
    values.into_iter().map(|x|match x{Value::Vector(v)if v.iter().all(|x|x.is_finite())=>Ok(v),_=>Err("invalid point vector value".into())}).collect()
}
fn set_position(p:&P)->R<Mesh>{
    let m=input(p,false)?;let selected=select(m,Domain::Point,p)?;
    if !selected.iter().any(|&s|s){return Ok(m.clone());}
    let ctx=Context::new(m).ok_or("invalid point field context")?;
    let n=m.vertices.len();
    let position=vector_field(&ctx,p.get("Position"),true,n)?;
    let offset=vector_field(&ctx,p.get("Offset"),false,n)?;
    let mut out=m.clone();
    for i in 0..n{
        if selected[i]{
            let v:F3=std::array::from_fn(|j|position[i][j]+offset[i][j]);
            if v.iter().any(|x|!x.is_finite()){return Err("nonfinite position field result".into());}
            out.vertices[i]=v.map(f64::from);
        }
    }
    if out.vertices!=m.vertices{out.analytical_source=None;}
    normals(&mut out)?;
    Ok(out)
}
fn static_mode(p:&P,labels:[&str;2],default:usize)->R<usize>{
    match p.get("Mode"){
        None=>Ok(default),
        Some(V::Text(s))=>labels.iter().position(|x|x.eq_ignore_ascii_case(s)).ok_or_else(||"invalid geometry node mode".into()),
        Some(V::Menu{selected,items})=>{
            crate::w2_dynamics::validate_menu(*selected,items)?;
            if items.len()!=2||!items.iter().enumerate().all(|(i,x)|x.id==i as i32&&labels[i]==x.name){return Err("static mode menu schema conflict".into());}
            Ok(*selected as usize)
        }
        _=>Err("invalid geometry node mode socket".into())
    }
}
fn transform(p:&P)->R<Mesh>{
    let m=input(p,false)?;
    let mode=static_mode(p,["Components","Matrix"],0)?;
    let matrix=if mode==0{
        let mut tr=P::new();
        for k in ["Translation","Rotation","Scale"]{if let Some(v)=p.get(k){tr.insert(k.into(),v.clone());}}
        // Legacy catalogue aliases a translation Offset when no actual
        // Translation is supplied; actual socket uses Translation.
        if !tr.contains_key("Translation"){if let Some(v)=p.get("Offset"){tr.insert("Translation".into(),v.clone());}}
        match crate::eval_blender_node("FunctionNodeCombineTransform",&tr){
            Some(V::Matrix4(a))=>a,Some(V::InvalidInput(s))=>return Err(s),_=>return Err("transform matrix construction failed".into())
        }
    }else{
        match p.get("Transform"){None=>[1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.,0.,0.,0.,0.,1.],Some(V::Matrix4(a))=>*a,_=>return Err("matrix transform socket required".into())}
    };
    let mut a=[0f32;16];for(i,&v)in matrix.iter().enumerate(){a[i]=f32_checked(v)?;}
    let mut out=m.clone();
    for v in &mut out.vertices{
        let p=v32(*v)?;
        // Geometry Transform uses affine point transformation even if its
        // 4x4 socket has a perspective row, unlike Project Point.
        let x:F3=std::array::from_fn(|r|a[4*r]*p[0]+a[4*r+1]*p[1]+a[4*r+2]*p[2]+a[4*r+3]);
        if x.iter().any(|x|!x.is_finite()){return Err("nonfinite transformed vertex".into());}
        *v=x.map(f64::from);
    }
    if out.vertices!=m.vertices{out.analytical_source=None;}
    normals(&mut out)?;Ok(out)
}
fn flip(p:&P)->R<Mesh>{
    let m=input(p,true)?;let chosen=select(m,Domain::Face,p)?;
    if !chosen.iter().any(|&b|b){return Ok(m.clone());}
    let mut out=m.clone();let total=m.faces.iter().map(|f|f.vertices.len()).sum::<usize>();
    for layer in &mut out.uv_layers{
        if layer.face_corner_uvs.len()!=m.faces.len(){return Err("UV face mask size".into());}
        for(i,row)in layer.face_corner_uvs.iter_mut().enumerate(){
            if row.len()!=m.faces[i].vertices.len(){return Err("UV corner count".into());}
            if chosen[i]{row[1..].reverse();}
        }
    }
    for attr in &mut out.custom_attributes{
        if attr.domain!="CORNER"{continue;}
        let mut start=0;
        macro_rules! flip_attr{($v:expr)=>{{if $v.len()!=total{return Err("corner attribute count".into());}
            for (i,f)in m.faces.iter().enumerate(){let end=start+f.vertices.len();if chosen[i]{$v[start+1..end].reverse();}start=end;}}}}
        match &mut attr.values{A::Float(v)=>flip_attr!(v),A::Int(v)=>flip_attr!(v),A::Bool(v)=>flip_attr!(v),A::Vec3(v)=>flip_attr!(v)}
    }
    for(i,f)in out.faces.iter_mut().enumerate(){if chosen[i]{f.vertices[1..].reverse();}}
    out.analytical_source=None;normals(&mut out)?;Ok(out)
}
fn root(parent:&mut[usize],mut i:usize)->usize{
    while parent[i]!=i{let next=parent[i];parent[i]=parent[next];i=next;}i
}
fn ekey(a:u32,b:u32)->[u32;2]{[a.min(b),a.max(b)]}
fn cell(x:F3,d:f32)->R<[i64;3]>{
    let mut key=[0i64;3];for i in 0..3{
        let v=(x[i]as f64/d as f64).floor();
        if !v.is_finite()||v<i64::MIN as f64||v>=i64::MAX as f64{return Err("merge spatial grid coordinate budget".into());}
        key[i]=v as i64;
    }Ok(key)
}
fn merge_all(pos:&[F3],selected:&[bool],distance:f32)->R<Vec<usize>>{
    let mut parent=(0..pos.len()).collect::<Vec<_>>();
    if distance==0.{return Ok(parent);}
    let mut grid=BTreeMap::<[i64;3],Vec<usize>>::new();
    for(i,&v)in pos.iter().enumerate(){if selected[i]{grid.entry(cell(v,distance)?).or_default().push(i);}}
    let mut checks=0usize;let d2=distance*distance;
    if !d2.is_finite(){return Err("merge distance square nonfinite".into());}
    for(i,&v)in pos.iter().enumerate(){
        if !selected[i]||parent[i]!=i{continue;}
        let k=cell(v,distance)?;
        for dx in -1..=1{for dy in -1..=1{for dz in -1..=1{
            let(Some(x),Some(y),Some(z))=(k[0].checked_add(dx),k[1].checked_add(dy),k[2].checked_add(dz))else{continue;};
            if let Some(bucket)=grid.get(&[x,y,z]){
                for &j in bucket{
                    checks+=1;if checks>MAX_CHECKS{return Err("merge pair work budget".into());}
                    // Seed selection is by original index. A point already
                    // assigned never becomes a seed, so no transitive chaining.
                    if j<=i||parent[j]!=j{continue;}
                    let d=sub(v,pos[j]);if dot(d,d)<=d2{parent[j]=i;}
                }
            }
        }}}
    }
    Ok(parent)
}
fn merge_connected(m:&Mesh,pos:&[F3],selected:&[bool],distance:f32)->R<Vec<usize>>{
    let mut parent=(0..pos.len()).collect::<Vec<_>>();
    let mut center=pos.to_vec();let mut count=vec![1usize;pos.len()];
    let d2=distance*distance;if !d2.is_finite(){return Err("merge distance square nonfinite".into());}
    for &[a,b]in &m.edges{
        let a=root(&mut parent,a as usize);let b=root(&mut parent,b as usize);
        if a==b||!selected[a]||!selected[b]{continue;}
        let (a,b)=(a.min(b),a.max(b));
        let d=sub(center[b],center[a]);
        if dot(d,d)<=d2{
            let total=count[a].checked_add(count[b]).ok_or("merge cluster size overflow")?;
            let factor=count[b]as f32/total as f32;
            for k in 0..3{center[a][k]+=d[k]*factor;}
            parent[b]=a;count[a]=total;
        }
    }
    Ok(parent)
}
fn equal_blend(g:&[usize])->Blend{
    let w=1./g.len()as f64;Blend(g.iter().map(|&i|(i,w)).collect())
}
fn mixed(a:&A,groups:&[Vec<usize>])->R<A>{
    macro_rules! build{($v:expr,$tag:ident,$f:expr)=>{{
        let mut out=Vec::with_capacity(groups.len());
        for g in groups{
            if g.is_empty()||g.iter().any(|&i|i>=$v.len()){return Err("invalid merge attribute provenance".into());}
            out.push(($f)(g));
        }
        A::$tag(out)
    }}}
    let out=match a{
        A::Float(v)=>build!(v,Float,|g:&Vec<usize>|g.iter().map(|&i|v[i]).sum::<f32>()/(g.len()as f32)),
        A::Int(v)=>build!(v,Int,|g:&Vec<usize>|(g.iter().map(|&i|v[i]as f64).sum::<f64>()/(g.len()as f64)).round()as i32),
        A::Bool(v)=>build!(v,Bool,|g:&Vec<usize>|2*g.iter().filter(|&&i|v[i]).count()>=g.len()),
        A::Vec3(v)=>build!(v,Vec3,|g:&Vec<usize>|std::array::from_fn(|j|g.iter().map(|&i|v[i][j]).sum::<f32>()/(g.len()as f32)))
    };
    if match &out{A::Float(v)=>v.iter().any(|x|!x.is_finite()),A::Vec3(v)=>v.iter().flatten().any(|x|!x.is_finite()),_=>false}{return Err("nonfinite merged attribute".into());}
    Ok(out)
}
fn face_key(v:&[u32])->Vec<u32>{
    let i=v.iter().enumerate().min_by_key(|(_,x)|*x).unwrap().0;
    let a=(0..v.len()).map(|j|v[(i+j)%v.len()]).collect::<Vec<_>>();
    let b=(0..v.len()).map(|j|v[(i+v.len()-j)%v.len()]).collect::<Vec<_>>();
    if a<b{a}else{b}
}
fn merge(p:&P)->R<Mesh>{
    let m=input(p,false)?;let mode=static_mode(p,["All","Connected"],0)?;
    let distance=match p.get("Distance"){None=>0.001,Some(V::Float(x))=>f32_checked(*x)?,Some(V::Int(x))=>f32_checked(*x as f64)?,_=>return Err("merge distance float required".into())};
    if distance<0.{return Err("negative merge distance".into());}
    let selected=select(m,Domain::Point,p)?;
    if !selected.iter().any(|&v|v){return Ok(m.clone());}
    let pos=m.vertices.iter().map(|&v|v32(v)).collect::<R<Vec<_>>>()?;
    let mut parent=if mode==0{merge_all(&pos,&selected,distance)?}else{merge_connected(m,&pos,&selected,distance)?};
    let mut clusters=BTreeMap::<usize,Vec<usize>>::new();
    for i in 0..parent.len(){let r=root(&mut parent,i);clusters.entry(r).or_default().push(i);}
    if clusters.len()==m.vertices.len(){return Ok(m.clone());}
    let point_groups=clusters.into_values().collect::<Vec<_>>();
    let mut map=vec![0u32;m.vertices.len()];
    for(i,g)in point_groups.iter().enumerate(){for &old in g{map[old]=i as u32;}}
    let mut edge_groups=BTreeMap::<[u32;2],Vec<usize>>::new();
    for(i,&[a,b])in m.edges.iter().enumerate(){
        let(a,b)=(map[a as usize],map[b as usize]);if a!=b{edge_groups.entry(ekey(a,b)).or_default().push(i);}
    }
    let mut face_groups=vec![];let mut corner_groups=vec![];let mut derived=vec![];
    let mut seen=BTreeSet::new();let mut base=0usize;
    for(i,f)in m.faces.iter().enumerate(){
        let mut vertices=vec![];let mut corners:Vec<Vec<usize>>=vec![];
        for(j,&old)in f.vertices.iter().enumerate(){
            let v=map[old as usize];
            if vertices.last()==Some(&v){corners.last_mut().unwrap().push(j);}else{vertices.push(v);corners.push(vec![j]);}
        }
        if vertices.len()>1&&vertices.first()==vertices.last(){
            vertices.pop();let tail=corners.pop().unwrap();corners[0].extend(tail);
        }
        if vertices.len()>=3{
            if vertices.iter().copied().collect::<BTreeSet<_>>().len()!=vertices.len(){
                return Err("nonconsecutive weld self-cycle requires polygon splitting".into());
            }
            if seen.insert(face_key(&vertices)){
                face_groups.push(vec![i]);
                corner_groups.extend(corners.iter().map(|g|g.iter().map(|&j|base+j).collect::<Vec<_>>()));
                derived.push(DerivedFace{source:i,vertices,corners:corners.iter().map(|g|equal_blend(g)).collect()});
            }
        }
        base+=f.vertices.len();
    }
    let edit=MeshAncestry{point:point_groups.iter().map(|g|equal_blend(g)).collect(),face:derived,extra_edges:edge_groups.keys().copied().collect()};
    let mut out=rebuild(m,&edit)?;
    // Native geometry ancestry already carries UVs, colors, groups, shape
    // keys and region membership. Blender GN weld uses mean/round/tie
    // mixing of custom attributes and all remapped edge origins; replace
    // the generic deformation provenance defaults explicitly.
    let eg=out.edges.iter().map(|&[a,b]|edge_groups.get(&ekey(a,b)).cloned().ok_or("missing merged edge provenance")).collect::<Result<Vec<_>,_>>()?;
    out.custom_attributes=m.custom_attributes.iter().map(|a|{
        let groups=match a.domain.as_str(){"POINT"=>&point_groups,"EDGE"=>&eg,"FACE"=>&face_groups,"CORNER"=>&corner_groups,_=>return Err("merge unsupported attribute domain".into())};
        Ok(CustomAttribute{name:a.name.clone(),domain:a.domain.clone(),values:mixed(&a.values,groups)?})
    }).collect::<R<Vec<_>>>()?;
    for(i,g)in point_groups.iter().enumerate(){
        let v:F3=std::array::from_fn(|j|g.iter().map(|&k|pos[k][j]).sum::<f32>()/(g.len()as f32));
        if v.iter().any(|x|!x.is_finite()){return Err("nonfinite merged position".into());}
        out.vertices[i]=v.map(f64::from);
    }
    out.analytical_source=None;normals(&mut out)?;Ok(out)
}
pub(crate) fn route(node:&str,p:&P)->Option<V>{
    let result=match node{
        "GeometryNodeSetPosition"=>set_position(p),"GeometryNodeTransform"=>transform(p),
        "GeometryNodeFlipFaces"=>flip(p),"GeometryNodeMergeByDistance"=>merge(p),
        _=>return None
    };
    Some(result.map(V::Geometry).unwrap_or_else(V::InvalidInput))
}

