//! Native mesh extrusion in vertex, edge, individual-face and region modes.
//! Output masks carry explicit evaluated domains; no invented anonymous field
//! identity. Every output element has source ancestry (or an explicit default).
use crate::{fields::mesh_fields::{Context,Domain,Expr,Value},CatalogValue as V,ListElementKind as K};
use crate::w2_domains::expr;
use crate::w2_mesh_ops::{input,select,normals,v32};
use aether_geometry::{Mesh,Face,AttributeValues as A,CustomAttribute,UvLayer,VertexGroup};
use std::collections::{BTreeMap,BTreeSet};
type P=BTreeMap<String,V>;
type R<T>=Result<T,String>;
type F3=[f32;3];
const LIMIT:usize=1_000_000;
fn key(a:u32,b:u32)->[u32;2]{[a.min(b),a.max(b)]}
fn name(d:Domain)->&'static str{match d{Domain::Point=>"POINT",Domain::Edge=>"EDGE",Domain::Face=>"FACE",Domain::Corner=>"CORNER",_=>unreachable!()}}
fn n(m:&Mesh,d:Domain)->usize{match d{Domain::Point=>m.vertices.len(),Domain::Edge=>m.edges.len(),Domain::Face=>m.faces.len(),_=>0}}
fn text<'a>(p:&'a P,key:&str,d:&'a str)->R<&'a str>{match p.get(key){None=>Ok(d),Some(V::Text(s))if !s.contains('\0')=>Ok(s),_=>Err(format!("invalid text socket {key}"))}}
fn scalar_field(ctx:&Context<'_>,v:Option<&V>,d:Domain,size:usize)->R<Vec<f32>>{
    if let Some(V::List{element,values})=v{
        if *element!=K::Float||values.len()!=size{return Err("extrude scale field list type/length".into());}
        crate::w2_lists::validate(*element,values).map_err(str::to_owned)?;
        return values.iter().map(|x|match x{V::Float(v)if (*v as f32).is_finite()=>Ok(*v as f32),_=>Err("invalid scale list".into())}).collect();
    }
    let ty=Value::Float(0.);
    let e=expr(v,ty,Value::Float(1.)).map_err(str::to_owned)?;
    ctx.evaluate(&e,d).ok_or("extrude scale field context")?.values.into_iter().map(|x|match x{
        Value::Float(v)if v.is_finite()=>Ok(v),_=>Err("invalid extrusion scale".into())
    }).collect()
}
fn vector_field(ctx:&Context<'_>,v:Option<&V>,d:Domain,size:usize)->R<Vec<F3>>{
    if let Some(V::List{element,values})=v{
        if *element!=K::Vec3||values.len()!=size{return Err("extrude offset field list type/length".into());}
        crate::w2_lists::validate(*element,values).map_err(str::to_owned)?;
        return values.iter().map(|x|match x{V::Vec3(v)=>v32(*v),_=>Err("invalid offset list".into())}).collect();
    }
    let ty=Value::Vector([0.;3]);
    let e=if v.is_none(){Expr::Normal}else{expr(v,ty,ty).map_err(str::to_owned)?};
    ctx.evaluate(&e,d).ok_or("extrude offset/normal field context")?.values.into_iter().map(|x|match x{
        Value::Vector(v)if v.iter().all(|x|x.is_finite())=>Ok(v),_=>Err("invalid extrusion vector".into())
    }).collect()
}
fn offsets(m:&Mesh,p:&P,d:Domain)->R<Vec<F3>>{
    let ctx=Context::new(m).ok_or("invalid extrude field context")?;
    let size=n(m,d);let v=vector_field(&ctx,p.get("Offset"),d,size)?;let s=scalar_field(&ctx,p.get("Offset Scale"),d,size)?;
    if v.len()!=size||s.len()!=size{return Err("extrude field length mismatch".into());}
    v.into_iter().zip(s).map(|(v,s)|{let x=v.map(|x|x*s);if x.iter().all(|x|x.is_finite()){Ok(x)}else{Err("nonfinite extrusion offset".into())}}).collect()
}
fn add(a:F3,b:F3)->F3{std::array::from_fn(|i|a[i]+b[i])}
fn offset_point(a:[f64;3],b:F3)->R<[f64;3]>{
    let x=add(v32(a)?,b);if x.iter().any(|x|!x.is_finite()){return Err("nonfinite extruded point".into());}Ok(x.map(f64::from))
}
fn mean_offset(v:&[F3],g:&[usize])->F3{
    if g.is_empty(){[0.;3]}else{std::array::from_fn(|j|g.iter().map(|&i|v[i][j]).sum::<f32>()/(g.len()as f32))}
}
struct Topology {
    face_edges:Vec<Vec<usize>>,
    edge_faces:Vec<Vec<usize>>,
    vert_edges:Vec<Vec<usize>>,
    corner_base:Vec<usize>,
}
impl Topology{
    fn new(m:&Mesh)->R<Self>{
        let edge_index=m.edges.iter().enumerate().map(|(i,&[a,b])|(key(a,b),i)).collect::<BTreeMap<_,_>>();
        let mut face_edges=vec![];let mut edge_faces=vec![vec![];m.edges.len()];
        let mut vert_edges=vec![vec![];m.vertices.len()];let mut corner_base=vec![0];
        for(i,&[a,b])in m.edges.iter().enumerate(){vert_edges[a as usize].push(i);vert_edges[b as usize].push(i);}
        for(i,f)in m.faces.iter().enumerate(){
            if f.vertices.iter().copied().collect::<BTreeSet<_>>().len()!=f.vertices.len(){return Err("extrude ambiguous repeated source face corner".into());}
            let e=f.vertices.iter().zip(f.vertices.iter().cycle().skip(1)).map(|(&a,&b)|edge_index.get(&key(a,b)).copied().ok_or("source face edge missing")).collect::<Result<Vec<_>,_>>()?;
            for &j in &e{edge_faces[j].push(i);}
            corner_base.push(corner_base[i]+f.vertices.len());face_edges.push(e);
        }
        Ok(Self{face_edges,edge_faces,vert_edges,corner_base})
    }
    fn corner(&self,m:&Mesh,face:usize,vertex:u32)->R<usize>{
        m.faces[face].vertices.iter().position(|&x|x==vertex).map(|i|self.corner_base[face]+i).ok_or_else(||"extruded corner provenance absent".into())
    }
    fn starts_at(&self,m:&Mesh,face:usize,edge:usize,vertex:u32)->R<bool>{
        self.face_edges[face].iter().position(|&e|e==edge).map(|i|m.faces[face].vertices[i]==vertex).ok_or_else(||"extruded side direction missing".into())
    }
}
struct Builder{
    positions:Vec<[f64;3]>,edges:Vec<[u32;2]>,faces:Vec<Face>,
    point_src:Vec<usize>,edge_src:Vec<Vec<usize>>,face_src:Vec<Vec<usize>>,
    corner_src:Vec<Vec<Vec<usize>>>,
    side_faces:usize,
}
impl Builder{
    fn new(m:&Mesh,t:&Topology)->Self{
        Self{positions:m.vertices.clone(),edges:m.edges.clone(),faces:m.faces.clone(),
            point_src:(0..m.vertices.len()).collect(),edge_src:(0..m.edges.len()).map(|i|vec![i]).collect(),
            face_src:(0..m.faces.len()).map(|i|vec![i]).collect(),
            corner_src:m.faces.iter().enumerate().map(|(i,f)|(0..f.vertices.len()).map(|j|vec![t.corner_base[i]+j]).collect()).collect(),side_faces:0}
    }
    fn add_vertex(&mut self,m:&Mesh,v:usize,offset:F3)->R<u32>{
        if self.positions.len()>=LIMIT{return Err("extrude point budget".into());}
        let id=self.positions.len()as u32;
        self.positions.push(offset_point(m.vertices[v],offset)?);self.point_src.push(v);Ok(id)
    }
    fn add_edge(&mut self,ab:[u32;2],source:Vec<usize>)->R<()>{
        if self.edges.len()>=LIMIT||ab[0]==ab[1]{return Err("extrude edge budget or loop".into());}
        self.edges.push(ab);self.edge_src.push(source);Ok(())
    }
    fn add_face(&mut self,vs:[u32;4],source:Vec<usize>,corners:[Vec<usize>;4])->R<()>{
        if self.faces.len()>=LIMIT/4||vs.iter().copied().collect::<BTreeSet<_>>().len()!=4{return Err("extrude side quad topology/budget".into());}
        self.faces.push(Face{vertices:vs.to_vec(),material_index:0,smooth:false});
        self.face_src.push(source);self.corner_src.push(corners.to_vec());self.side_faces+=1;Ok(())
    }
}
fn mix_groups(a:&A,groups:&[Vec<usize>])->R<A>{
    macro_rules! build{($v:expr,$tag:ident,$default:expr,$f:expr)=>{{
        let mut out=Vec::with_capacity(groups.len());
        for g in groups{
            if g.iter().any(|&i|i>=$v.len()){return Err("invalid extrude attribute provenance".into());}
            out.push(if g.is_empty(){$default}else{($f)(g)});
        }
        A::$tag(out)
    }}}
    let out=match a{
        A::Float(v)=>build!(v,Float,0.,|g:&Vec<usize>|g.iter().map(|&i|v[i]).sum::<f32>()/(g.len()as f32)),
        A::Int(v)=>build!(v,Int,0,|g:&Vec<usize>|(g.iter().map(|&i|v[i]as f64).sum::<f64>()/(g.len()as f64)).round()as i32),
        // Extrude propagates selections with OR, unlike Merge by Distance.
        A::Bool(v)=>build!(v,Bool,false,|g:&Vec<usize>|g.iter().any(|&i|v[i])),
        A::Vec3(v)=>build!(v,Vec3,[0.;3],|g:&Vec<usize>|std::array::from_fn(|j|g.iter().map(|&i|v[i][j]).sum::<f32>()/(g.len()as f32)))
    };
    if match &out{A::Float(v)=>v.iter().any(|x|!x.is_finite()),A::Vec3(v)=>v.iter().flatten().any(|x|!x.is_finite()),_=>false}{return Err("nonfinite extrude attribute".into());}
    Ok(out)
}
fn finish(m:&Mesh,b:Builder)->R<Mesh>{
    if b.positions.len()!=b.point_src.len()||b.edges.len()!=b.edge_src.len()||b.faces.len()!=b.face_src.len()||b.faces.len()!=b.corner_src.len(){return Err("extrusion provenance length".into());}
    let mut faces=b.faces;
    let mut flat_corners=vec![];
    for(i,f)in faces.iter_mut().enumerate(){
        if f.vertices.len()!=b.corner_src[i].len()||f.vertices.iter().any(|&v|v as usize>=b.positions.len())||b.face_src[i].iter().any(|&j|j>=m.faces.len()){
            return Err("invalid extruded face provenance".into());
        }
        let g=&b.face_src[i];if g.is_empty(){f.material_index=0;f.smooth=true;}
        else{f.material_index=(g.iter().map(|&j|m.faces[j].material_index as f64).sum::<f64>()/(g.len()as f64)).round()as u32;f.smooth=g.iter().all(|&j|m.faces[j].smooth);}
        flat_corners.extend(b.corner_src[i].iter().cloned());
        if flat_corners.len()>LIMIT{return Err("extrude corner budget".into());}
    }
    let edge_keys=b.edges.iter().map(|&[a,b]|key(a,b)).collect::<BTreeSet<_>>();
    if edge_keys.len()!=b.edges.len()||faces.iter().any(|f|f.vertices.iter().zip(f.vertices.iter().cycle().skip(1)).any(|(&a,&b)|!edge_keys.contains(&key(a,b)))){
        return Err("extruded mesh edge incidence is invalid".into());
    }
    let point_groups=b.point_src.iter().map(|&i|vec![i]).collect::<Vec<_>>();
    let mut out=Mesh::new(&m.name,b.positions,faces);out.edges=b.edges;out.source_precision=m.source_precision;out.material_slots=m.material_slots.clone();
    for a in &m.custom_attributes{
        let source=match a.domain.as_str(){"POINT"=>&point_groups,"EDGE"=>&b.edge_src,"FACE"=>&b.face_src,"CORNER"=>&flat_corners,_=>return Err("unsupported extrude attribute domain".into())};
        out.custom_attributes.push(CustomAttribute{name:a.name.clone(),domain:a.domain.clone(),values:mix_groups(&a.values,source)?});
    }
    for uv in &m.uv_layers{
        let flat=uv.face_corner_uvs.iter().flatten().copied().collect::<Vec<_>>();
        let mut rows=vec![];for groups in &b.corner_src{
            let mut row=vec![];
            for g in groups{
                if g.iter().any(|&i|i>=flat.len()){return Err("invalid extrude UV ancestry".into());}
                let uv=if g.is_empty(){[0.;2]}else{std::array::from_fn(|j|g.iter().map(|&i|flat[i][j]).sum::<f32>()/(g.len()as f32))};
                row.push(uv);
            }rows.push(row);
        }
        out.uv_layers.push(UvLayer{name:uv.name.clone(),face_corner_uvs:rows});
    }
    for(name,colors)in &m.vertex_colors{out.vertex_colors.insert(name.clone(),b.point_src.iter().map(|&i|colors[i]).collect());}
    for group in &m.vertex_groups{
        let weights=group.weights.iter().copied().collect::<BTreeMap<_,_>>();
        out.vertex_groups.push(VertexGroup{name:group.name.clone(),weights:b.point_src.iter().enumerate().filter_map(|(i,&v)|weights.get(&(v as u32)).map(|&w|(i as u32,w))).collect()});
    }
    for region in &m.regions{
        let src=region.face_indices.iter().copied().collect::<BTreeSet<_>>();
        let mut r=region.clone();r.face_indices=b.face_src.iter().enumerate().filter_map(|(i,g)|g.iter().any(|&j|src.contains(&(j as u32))).then_some(i as u32)).collect();out.regions.push(r);
    }
    out.analytical_source=None;normals(&mut out)?;Ok(out)
}
fn extrude_vertices(m:&Mesh,t:&Topology,selected:&[bool],off:&[F3])->R<Builder>{
    let mut b=Builder::new(m,t);
    for(i,&s)in selected.iter().enumerate(){if s{
        let v=b.add_vertex(m,i,off[i])?;b.add_edge([i as u32,v],t.vert_edges[i].clone())?;
    }}
    Ok(b)
}
fn extrude_edges(m:&Mesh,t:&Topology,selected:&[bool],off:&[F3])->R<Builder>{
    let mut b=Builder::new(m,t);let mut vert_sources=vec![vec![];m.vertices.len()];
    let chosen=selected.iter().enumerate().filter_map(|(i,&b)|b.then_some(i)).collect::<Vec<_>>();
    for &i in &chosen{for &v in &m.edges[i]{vert_sources[v as usize].push(i);}}
    let mut top=vec![None;m.vertices.len()];
    for(i,g)in vert_sources.iter().enumerate(){if !g.is_empty(){
        let v=b.add_vertex(m,i,mean_offset(off,g))?;top[i]=Some(v);b.add_edge([i as u32,v],g.clone())?;
    }}
    for &i in &chosen{
        let [a0,b0]=m.edges[i];let a1=top[a0 as usize].ok_or("missing extruded edge endpoint")?;let b1=top[b0 as usize].ok_or("missing extruded edge endpoint")?;
        b.add_edge([a1,b1],vec![i])?;
    }
    for &i in &chosen{
        let[a0,b0]=m.edges[i];let a1=top[a0 as usize].unwrap();let b1=top[b0 as usize].unwrap();
        let connected=&t.edge_faces[i];
        let start=if connected.len()==1{t.starts_at(m,connected[0],i,a0)?}else{true};
        let ca=connected.iter().map(|&f|t.corner(m,f,a0)).collect::<R<Vec<_>>>()?;
        let cb=connected.iter().map(|&f|t.corner(m,f,b0)).collect::<R<Vec<_>>>()?;
        if start{b.add_face([a0,a1,b1,b0],connected.clone(),[ca.clone(),ca,cb.clone(),cb])?;}
        else{b.add_face([a0,b0,b1,a1],connected.clone(),[ca.clone(),cb.clone(),cb,ca])?;}
    }
    Ok(b)
}
fn extrude_individual(m:&Mesh,t:&Topology,selected:&[bool],off:&[F3])->R<Builder>{
    let mut b=Builder::new(m,t);let mut maps=BTreeMap::<usize,Vec<u32>>::new();
    for(i,&s)in selected.iter().enumerate(){if s{
        let f=&m.faces[i];let mut top=vec![];
        for(j,&old)in f.vertices.iter().enumerate(){
            let v=b.add_vertex(m,old as usize,off[i])?;top.push(v);
            let prev=(j+f.vertices.len()-1)%f.vertices.len();
            b.add_edge([old,v],vec![t.face_edges[i][j],t.face_edges[i][prev]])?;
        }
        b.faces[i].vertices=top.clone();maps.insert(i,top);
    }}
    for(&i,top)in &maps{
        for j in 0..top.len(){let k=(j+1)%top.len();b.add_edge([top[j],top[k]],vec![t.face_edges[i][j]])?;}
    }
    for(&i,top)in &maps{
        let f=&m.faces[i];for j in 0..top.len(){
            let k=(j+1)%top.len();let c=t.corner_base[i]+j;let d=t.corner_base[i]+k;
            b.add_face([top[k],top[j],f.vertices[j],f.vertices[k]],vec![i],[vec![d],vec![c],vec![c],vec![d]])?;
        }
    }
    Ok(b)
}
fn extrude_region(m:&Mesh,t:&Topology,selected:&[bool],off:&[F3])->R<Builder>{
    let mut b=Builder::new(m,t);let mut vert_faces=vec![vec![];m.vertices.len()];
    for(i,&s)in selected.iter().enumerate(){if s{for &v in &m.faces[i].vertices{vert_faces[v as usize].push(i);}}}
    let mut boundary=vec![];let mut new_inner=vec![];let mut inner=vec![];
    for(i,faces)in t.edge_faces.iter().enumerate(){
        let chosen=faces.iter().copied().filter(|&f|selected[f]).collect::<Vec<_>>();
        if chosen.len()==1{boundary.push((i,chosen[0]));}
        else if chosen.len()>1{
            if chosen.len()<faces.len(){new_inner.push(i);}else{inner.push(i);}
        }
    }
    // Boundary vertices follow insertion order of oriented source edge
    // endpoints; duplicate inner-edge vertices follow afterward.
    let mut top=vec![None;m.vertices.len()];let mut boundary_vertices=vec![];
    for &(i,_)in &boundary{for &v in &m.edges[i]{
        if top[v as usize].is_none(){
            let u=b.add_vertex(m,v as usize,mean_offset(off,&vert_faces[v as usize]))?;
            top[v as usize]=Some(u);boundary_vertices.push(v);
        }
    }}
    for &i in &new_inner{for &v in &m.edges[i]{
        if top[v as usize].is_none(){top[v as usize]=Some(b.add_vertex(m,v as usize,mean_offset(off,&vert_faces[v as usize]))?);}
    }}
    let mut vertex_boundary=vec![vec![];m.vertices.len()];
    for &(i,_)in &boundary{for &v in &m.edges[i]{vertex_boundary[v as usize].push(i);}}
    for v in boundary_vertices{b.add_edge([v,top[v as usize].unwrap()],vertex_boundary[v as usize].clone())?;}
    for &(i,_)in &boundary{
        let[a,c]=m.edges[i];b.add_edge([top[a as usize].unwrap(),top[c as usize].unwrap()],vec![i])?;
    }
    for &i in &new_inner{
        let[a,c]=m.edges[i];b.add_edge([top[a as usize].unwrap(),top[c as usize].unwrap()],vec![i])?;
    }
    for &i in &inner{for v in &mut b.edges[i]{if let Some(new)=top[*v as usize]{*v=new;}}}
    for(i,&s)in selected.iter().enumerate(){if s{for v in &mut b.faces[i].vertices{if let Some(new)=top[*v as usize]{*v=new;}}}}
    for &(i,f)in &boundary{
        let[a0,b0]=m.edges[i];let a1=top[a0 as usize].unwrap();let b1=top[b0 as usize].unwrap();
        let ca=vec![t.corner(m,f,a0)?];let cb=vec![t.corner(m,f,b0)?];
        if t.starts_at(m,f,i,a0)?{b.add_face([a1,a0,b0,b1],vec![f],[ca.clone(),ca,cb.clone(),cb])?;}
        else{b.add_face([a1,b1,b0,a0],vec![f],[ca.clone(),cb.clone(),cb,ca])?;}
    }
    for(i,g)in vert_faces.iter().enumerate(){if !g.is_empty()&&top[i].is_none(){b.positions[i]=offset_point(m.vertices[i],mean_offset(off,g))?;}}
    Ok(b)
}
struct Output{mesh:Mesh,top_domain:Domain,side_domain:Domain,top:Vec<bool>,side:Vec<bool>}
fn extrude(p:&P)->R<Output>{
    let m=input(p,true)?;
    let mode=text(p,"Mode","FACES")?;
    let(top_domain,side_domain,selection_domain)=match mode{
        "VERTICES"=>(Domain::Point,Domain::Edge,Domain::Point),
        "EDGES"=>(Domain::Edge,Domain::Face,Domain::Edge),
        "FACES"=>(Domain::Face,Domain::Face,Domain::Face),
        _=>return Err("unsupported extrude mode".into())
    };
    let selected=if !p.contains_key("Selection")&&p.contains_key("Face Index"){
        if mode!="FACES"{return Err("legacy Face Index applies only to face extrusion".into());}
        let Some(V::Int(i))=p.get("Face Index")else{return Err("Face Index must be integer".into());};
        let j=usize::try_from(*i).map_err(|_|"invalid Face Index")?;
        if j>=m.faces.len(){return Err("Face Index out of range".into());}
        (0..m.faces.len()).map(|x|x==j).collect()
    }else{select(m,selection_domain,p)?};
    
    if !selected.iter().any(|&s|s){
        return Ok(Output{mesh:m.clone(),top_domain,side_domain,top:vec![false;n(m,top_domain)],side:vec![false;n(m,side_domain)]});
    }
    if !m.shape_keys.is_empty(){return Err("Extrude Mesh expects evaluated geometry; resolve shape keys first".into());}
    let off=offsets(m,p,selection_domain)?;let t=Topology::new(m)?;
    let individual=match p.get("Individual"){None=>true,Some(V::Bool(v))=>*v,_=>return Err("invalid Individual socket".into())};
    let b=match mode{"VERTICES"=>extrude_vertices(m,&t,&selected,&off)?,"EDGES"=>extrude_edges(m,&t,&selected,&off)?,"FACES"=>if individual{extrude_individual(m,&t,&selected,&off)?}else{extrude_region(m,&t,&selected,&off)?},_=>unreachable!()};
    let selected_count=selected.iter().filter(|&&s|s).count();
    let side_count=if mode=="VERTICES"{b.edges.len()-m.edges.len()}else{b.side_faces};
    let out=finish(m,b)?;
    let mut top=vec![false;n(&out,top_domain)];
    let mut side=vec![false;n(&out,side_domain)];
    let top_size=top.len();let side_size=side.len();
    match mode{
        "VERTICES"|"EDGES"=>top[top_size-selected_count..].fill(true),
        "FACES"=>top[..selected.len()].copy_from_slice(&selected),
        _=>unreachable!()
    }
    side[side_size-side_count..].fill(true);
    Ok(Output{mesh:out,top_domain,side_domain,top,side})
}
fn run(p:&P)->R<V>{
    let mut e=extrude(p)?;
    let o=text(p,"Output","Mesh")?;
    match o{
        "Top"=>return Ok(V::List{element:K::Bool,values:e.top.into_iter().map(V::Bool).collect()}),
        "Side"=>return Ok(V::List{element:K::Bool,values:e.side.into_iter().map(V::Bool).collect()}),
        "Top Domain"=>return Ok(V::Text(name(e.top_domain).into())),
        "Side Domain"=>return Ok(V::Text(name(e.side_domain).into())),
        "Mesh"|"Geometry"=>{},
        _=>return Err("unknown extrude output".into())
    }
    for(k,domain,v)in [("Top Attribute",e.top_domain,e.top),("Side Attribute",e.side_domain,e.side)]{
        if let Some(x)=p.get(k){
            let V::Text(n)=x else{return Err("capture attribute name must be text".into());};
            if n.is_empty()||n.len()>256||n.contains('\0')||e.mesh.custom_attributes.iter().any(|a|a.name==*n)||n=="position"||n=="material_index"||n.starts_with('.'){return Err("invalid/conflicting explicit extrude capture name".into());}
            e.mesh.custom_attributes.push(CustomAttribute{name:n.clone(),domain:name(domain).into(),values:A::Bool(v)});
        }
    }
    Ok(V::Geometry(e.mesh))
}
pub(crate) fn route(node:&str,p:&P)->Option<V>{
    if node!="GeometryNodeExtrudeMesh"{return None;}
    Some(run(p).unwrap_or_else(V::InvalidInput))
}

