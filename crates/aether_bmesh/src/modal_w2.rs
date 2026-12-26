//! Native modal-operation kernels. Explicit geometry/parameters replace mouse context.
use aether_geometry::{Mesh,canon_edge,build_edge_to_faces,edit_provenance::{Blend,DerivedFace,MeshAncestry,rebuild}};
use aether_math::Vec3;
use std::collections::{BTreeMap,BTreeSet,VecDeque};

pub struct EditPreview{pub mesh:Mesh,pub inserted_vertices:Vec<u32>,pub inserted_edges:Vec<[u32;2]>}
fn validate(m:&Mesh)->Result<(),String>{
    if m.vertices.iter().flatten().any(|x|!x.is_finite())||m.vertices.len()>250_000||m.faces.len()>250_000{return Err("mesh capacity/nonfinite".into())}
    if m.edges.iter().any(|e|e[0]as usize>=m.vertices.len()||e[1]as usize>=m.vertices.len()||e[0]==e[1]){return Err("invalid mesh edge".into())}
    if m.faces.iter().any(|f| f.vertices.len()<3||f.vertices.iter().any(|&v|v as usize>=m.vertices.len())||f.vertices.iter().copied().collect::<BTreeSet<_>>().len()!=f.vertices.len()){return Err("invalid mesh face".into())}
    Ok(())
}
/// Blender loopcut through a connected opposite-edge quad strip. t is measured
/// from the smaller endpoint index of seed, not from an unspecified mouse position.
/// Winding transports t correctly. Boundary/disconnected paths are intentional.
pub fn loop_cut(m:&Mesh,seed:[u32;2],cuts:&[f64])->Result<EditPreview,String>{
    validate(m)?;
    let seed=canon_edge(seed[0],seed[1]);let inc=build_edge_to_faces(m);
    if seed[0]==seed[1]||cuts.is_empty()||cuts.len()>128||cuts.iter().any(|t|!t.is_finite()||*t<=0.||*t>=1.)||
        cuts.windows(2).any(|p|p[0]>=p[1]){return Err("invalid loopcut fractions or seed".into())}
    if !inc.contains_key(&seed){return Err("seed edge has no faces".into())}
    let mut rail=BTreeMap::from([(seed,false)]);let mut work=VecDeque::from([seed]);
    while let Some(edge)=work.pop_front(){
        let rev=rail[&edge];let fs=&inc[&edge];
        if fs.len()>2{return Err("nonmanifold loopcut edge".into())}
        for &fi in fs{let f=&m.faces[fi as usize];let v=&f.vertices;if v.len()!=4{return Err("loopcut reaches nonquad; explicit alternate path needed".into())}
            let i=(0..4).find(|&j|canon_edge(v[j],v[(j+1)%4])==edge).ok_or("broken incidence")?;
            let a=v[i];let b=v[(i+1)%4];let d=v[(i+3)%4];let c=v[(i+2)%4];
            let opp=canon_edge(d,c);let r=rev^(a>b)^(d>c);
            if let Some(&known)=rail.get(&opp){if known!=r && cuts.iter().zip(cuts.iter().rev()).any(|(x,y)|(x+y-1.).abs()>1e-12){return Err("non-orientable strip fractions".into())}}
            else{rail.insert(opp,r);work.push_back(opp);}
        }
    }
    if m.vertices.len()+rail.len()*cuts.len()>1_000_000{return Err("loopcut vertex budget".into())}
    let mut ancestry=MeshAncestry{point:(0..m.vertices.len()).map(Blend::one).collect(),face:vec![],extra_edges:vec![]};
    let mut inserted=vec![]; let mut edges=BTreeMap::new();
    for (&[a,b],&r) in &rail{let mut list=vec![];for &t in cuts{let t=if r{1.-t}else{t};let id=ancestry.point.len()as u32;
        ancestry.point.push(Blend::pair(a as usize,b as usize,t));inserted.push(id);list.push(id);}
        edges.insert([a,b],list);
    }
    let mut new_edges=vec![];
    for (fi,f) in m.faces.iter().enumerate(){let v=&f.vertices;let n=v.len();let selected:Vec<_>=(0..n).filter(|&j|rail.contains_key(&canon_edge(v[j],v[(j+1)%n]))).collect();
        if selected.is_empty(){ancestry.face.push(DerivedFace{source:fi,vertices:v.clone(),corners:(0..n).map(Blend::one).collect()});continue}
        if n!=4||selected.len()!=2||selected[1]!=selected[0]+2{return Err("crossing quad strips".into())}
        let i=selected[0];let(a,b,d,c)=(i,(i+1)%4,(i+3)%4,(i+2)%4);
        let seq=|a:usize,b:usize|{let e=canon_edge(v[a],v[b]);let mut xs=vec![(v[a],Blend::one(a),0.)];
            for (&id,&t) in edges[&e].iter().zip(cuts){let t=if rail[&e]^(v[a]>v[b]){1.-t}else{t};xs.push((id,Blend::pair(a,b,t),t));}xs.push((v[b],Blend::one(b),1.));xs.sort_by(|x,y|x.2.total_cmp(&y.2));xs};
        let lower=seq(a,b);let upper=seq(d,c);
        for k in 0..lower.len()-1{let q=[&lower[k],&lower[k+1],&upper[k+1],&upper[k]];
            ancestry.face.push(DerivedFace{source:fi,vertices:q.iter().map(|x|x.0).collect(),corners:q.iter().map(|x|x.1.clone()).collect()});}
        for k in 1..lower.len()-1{new_edges.push(canon_edge(lower[k].0,upper[k].0));}
    }
    for &e in &m.edges{let e=canon_edge(e[0],e[1]);if !inc.contains_key(&e){ancestry.extra_edges.push(e)}}
    let mesh=rebuild(m,&ancestry)?;
    Ok(EditPreview{mesh,inserted_vertices:inserted,inserted_edges:new_edges})
}
/// Explicit per-vertex slide rails. Negative factor travels toward first rail,
/// positive toward second rail. A single rail uses the second endpoint. Preview
/// calculates from the original mesh every time; no accumulation of drag deltas.
pub fn vertex_slide(mesh:&Mesh,rails:&BTreeMap<u32,[Option<u32>;2]>,factor:f64,clamp:bool)->Result<Mesh,String>{
    validate(mesh)?;if rails.is_empty()||!factor.is_finite(){return Err("invalid slide factor or rails".into())}
    let t=if clamp{factor.clamp(-1.,1.)}else{factor};let actual:BTreeSet<_>=mesh.edges.iter().map(|&[a,b]|canon_edge(a,b)).collect();
    let mut out=mesh.clone();
    for (&v,pair)in rails{
        let p=Vec3::from_array(*mesh.vertices.get(v as usize).ok_or("slide point index")?);
        for &w in pair.iter().flatten(){if !actual.contains(&canon_edge(v,w)){return Err("slide rail is not incident edge".into())}}
        let selected=if t<0.{pair[0]}else{pair[1]};let rail=selected.or(pair[1]).or(pair[0]).ok_or("empty rail")?;
        let sign=if selected.is_some(){t.abs()}else{-t.abs()};
        let q=Vec3::from_array(*mesh.vertices.get(rail as usize).ok_or("slide rail index")?);
        let q=(p+(q-p)*sign).to_array();
        if q.iter().any(|x|!x.is_finite()){return Err("nonfinite slide output".into())}
        out.vertices[v as usize]=q;
    }
    out.analytical_source=None;out.recompute_normals();Ok(out)
}
/// Straight plane cut preview across convex polygons with two interior edge crossings.
/// Faces are split, not merely given extra vertices. Mesh, attributes, and selection
/// are returned transactionally. Vertex-on-plane crossings share existing vertices.
pub fn knife_plane(mesh:&Mesh,origin:[f64;3],normal:[f64;3],epsilon:f64)->Result<EditPreview,String>{
    validate(mesh)?;
    if origin.iter().chain(&normal).any(|x|!x.is_finite())||!epsilon.is_finite()||epsilon<0.{return Err("invalid knife plane".into())}
    let normal=Vec3::from_array(normal).try_normalize().ok_or("zero plane normal")?;let p=Vec3::from_array(origin);
    let signed:Vec<_>=mesh.vertices.iter().map(|&v|{let d=(Vec3::from_array(v)-p).dot(normal);if d.abs()<=epsilon{0.}else{d}}).collect();
    let mut a=MeshAncestry{point:(0..mesh.vertices.len()).map(Blend::one).collect(),face:vec![],extra_edges:vec![]};let mut splits=BTreeMap::new();let mut new_edges=vec![];
    for &[x,y] in &mesh.edges{if x as usize>=signed.len()||y as usize>=signed.len(){return Err("edge index".into())}
        let e=canon_edge(x,y);let x=e[0]as usize;let y=e[1]as usize;if (signed[x]>0.&&signed[y]<0.)||(signed[x]<0.&&signed[y]>0.){
            let t=signed[x]/(signed[x]-signed[y]);let i=a.point.len()as u32;a.point.push(Blend::pair(x,y,t));splits.insert(e,i);}}
    for(fi,f)in mesh.faces.iter().enumerate(){let n=f.vertices.len();let mut ring=vec![];let mut on=vec![];
        for j in 0..n{let v=f.vertices[j];let k=(j+1)%n;let w=f.vertices[k];if signed[v as usize]==0.{on.push(ring.len())}ring.push((v,Blend::one(j)));
            if let Some(&id)=splits.get(&canon_edge(v,w)){on.push(ring.len());let t=signed[v as usize]/(signed[v as usize]-signed[w as usize]);ring.push((id,Blend::pair(j,k,t)));}}
        let emit=|r:&[(u32,Blend)]|DerivedFace{source:fi,vertices:r.iter().map(|x|x.0).collect(),corners:r.iter().map(|x|x.1.clone()).collect()};
        let pos=f.vertices.iter().any(|&v|signed[v as usize]>0.);let neg=f.vertices.iter().any(|&v|signed[v as usize]<0.);
        if pos&&neg{
            // Intersections with simple planar polygons may form several disjoint
            // inside chords. Build oriented cycles rather than joining the pieces
            // into a self-intersecting clipped ring.
            let signs:Vec<_>=ring.iter().map(|(i,_)|if *i as usize>=signed.len(){0.}else{signed[*i as usize]}).collect();
            let nn=ring.len();let mut crossings=vec![];
            for &i in &on{let a=signs[(i+nn-1)%nn];let b=signs[(i+1)%nn];
                if a==0.||b==0.{return Err("knife overlap along polygon boundary requires explicit coplanar context".into())}
                if (a>0.&&b<0.)||(a<0.&&b>0.){crossings.push(i)}
            }
            if crossings.len()<2||crossings.len()%2!=0{return Err("ambiguous knife crossing".into())}
            let mut newell=[0.;3];
            for j in 0..n{
                let a=mesh.vertices[f.vertices[j] as usize];
                let b=mesh.vertices[f.vertices[(j+1)%n] as usize];
                newell[0]+=(a[1]-b[1])*(a[2]+b[2]);
                newell[1]+=(a[2]-b[2])*(a[0]+b[0]);
                newell[2]+=(a[0]-b[0])*(a[1]+b[1]);
            }
            if newell.iter().any(|x|!x.is_finite()){return Err("nonfinite knife face normal".into())}
            let fnormal=Vec3::from_array(newell).try_normalize().ok_or("zero knife face normal")?;
            if fnormal.to_array().iter().any(|x|!x.is_finite()){return Err("nonfinite knife face normal".into())}
            let line=fnormal.cross(normal).try_normalize().ok_or("knife cannot resolve parallel face intersection")?;
            crossings.sort_by(|&i,&j|{
                let p=Vec3::from_array(a.point[ring[i].0 as usize].position(mesh));let q=Vec3::from_array(a.point[ring[j].0 as usize].position(mesh));
                line.dot(p).total_cmp(&line.dot(q))});
            let chords:Vec<_>=crossings.chunks_exact(2).map(|p|(p[0],p[1])).collect();
            for side in [1.,-1.]{
                let mut next=BTreeMap::new();let mut prev=BTreeSet::new();
                for j in 0..nn{let k=(j+1)%nn;if signs[j]*side>=0.&&signs[k]*side>=0.{
                    if next.insert(j,k).is_some()||!prev.insert(k){return Err("ambiguous knife cycle".into())}
                }}
                for &(i,j)in &chords{
                    let(i,j)=if !next.contains_key(&i)&&!prev.contains(&j){(i,j)}else if !next.contains_key(&j)&&!prev.contains(&i){(j,i)}else{return Err("knife chord cannot close directed boundary".into())};
                    next.insert(i,j);prev.insert(j);
                }
                while let Some(&start)=next.keys().next(){let mut cycle=vec![];let mut cur=start;
                    loop{cycle.push(ring[cur].clone());let next_v=next.remove(&cur).ok_or("unclosed knife cycle")?;cur=next_v;
                        if cur==start{break}if cycle.len()>nn{return Err("knife cycle budget".into())}}
                    if cycle.len()<3{return Err("degenerate knife face".into())}a.face.push(emit(&cycle));}
            }
            for(i,j)in chords{new_edges.push(canon_edge(ring[i].0,ring[j].0));}
        }else{a.face.push(emit(&ring));}
    }
    let incidence=build_edge_to_faces(mesh);for &[v,w]in &mesh.edges{let e=canon_edge(v,w);if !incidence.contains_key(&e){if let Some(&i)=splits.get(&e){a.extra_edges.extend([[v,i],[i,w]])}else{a.extra_edges.push(e)}}}
    if new_edges.is_empty() && splits.is_empty(){return Err("knife plane did not intersect geometry".into())}
    Ok(EditPreview{mesh:rebuild(mesh,&a)?,inserted_vertices:splits.values().copied().collect(),inserted_edges:new_edges})
}

/// Edge slide with explicit ordered side rails per selected vertex, matching the
/// numeric edge_slide element update (not mouse-facing rail discovery).
#[derive(Clone,Copy,Debug)]pub struct EdgeSlideOptions{pub factor:f64,pub even:bool,pub flipped:bool,pub clamp:bool,pub active_vertex:u32,pub unclamped_side:usize}
pub fn edge_slide(mesh:&Mesh,rails:&BTreeMap<u32,[Option<u32>;2]>,opt:EdgeSlideOptions)->Result<Mesh,String>{
    validate(mesh)?;
    if rails.is_empty()||!opt.factor.is_finite()||opt.unclamped_side>1{return Err("invalid edge-slide context".into())}
    let actual:BTreeSet<_>=mesh.edges.iter().map(|&[a,b]|canon_edge(a,b)).collect();
    let mut frames=BTreeMap::new();
    for(&v,rs)in rails{
        let p=Vec3::from_array(*mesh.vertices.get(v as usize).ok_or("slide point index")?);
        let mut sides=[p;2];for j in 0..2{if let Some(w)=rs[j]{if !actual.contains(&canon_edge(v,w)){return Err("non-incident slide rail".into())}
            sides[j]=Vec3::from_array(*mesh.vertices.get(w as usize).ok_or("slide rail index")?);}}
        if sides[0].distance_sq(sides[1])<1e-24{return Err("zero slide rail span".into())}
        frames.insert(v,(p,sides,sides[0].distance(sides[1])));
    }
    let factor=if opt.clamp{opt.factor.clamp(-1.,1.)}else{opt.factor};
    let active=frames.get(&opt.active_vertex).ok_or("active slide vertex not selected")?;
    let current_length=active.2*((if opt.flipped{factor}else{-factor})+1.)*0.5;
    let mut out=mesh.clone();
    for(v,(p,side,length))in frames{
        let q=if !opt.even{
            let signed_side=usize::from(factor<0.);
            let mut j=if opt.clamp{signed_side}else{opt.unclamped_side};
            if !opt.clamp&&side[j].distance_sq(p)<1e-24{j=1-j}
            let t=if opt.clamp||j==signed_side{factor.abs()}else{-factor.abs()};
            p+(side[j]-p)*t
        }else{
            // Blender's even path uses chord distance from active element and
            // line-point-factor for the kink at the original position.
            let (a,b)=if opt.flipped{(side[1],side[0])}else{(side[0],side[1])};
            let t=current_length.min(length)/length;let d=b-a;let mid=(p-a).dot(d)/d.length_sq();
            if t<mid{if mid.abs()<f32::EPSILON as f64{p}else{a+(p-a)*(t/mid)}}
            else if (1.-mid).abs()<f32::EPSILON as f64{p}else{p+(b-p)*((t-mid)/(1.-mid))}
        };
        out.vertices[v as usize]=q.to_array();
    }
    out.analytical_source=None;out.recompute_normals();Ok(out)
}

/// Numeric Blender transform.vert_slide stage after view-dependent rail selection.
/// Unlike the legacy signed two-rail helper, the selected edge is fixed and
/// clamping constrains [0,1]. Even travels a shared length measured on the
/// active vertex's rail, and Flip measures that length from the destination.
#[derive(Clone,Copy,Debug)]pub struct VertSlideOptions{pub factor:f64,pub even:bool,pub flipped:bool,pub clamp:bool,pub active_vertex:u32}
pub fn transform_vertex_slide(mesh:&Mesh,rails:&BTreeMap<u32,u32>,opt:VertSlideOptions)->Result<Mesh,String>{
    validate(mesh)?;
    if rails.is_empty() || !opt.factor.is_finite() || mesh.edges.iter().any(|e|e[0]as usize>=mesh.vertices.len()||e[1]as usize>=mesh.vertices.len()||e[0]==e[1]){return Err("invalid transform.vert_slide context".into())}
    let actual:BTreeSet<_>=mesh.edges.iter().map(|&[a,b]|canon_edge(a,b)).collect();
    let mut frames=BTreeMap::new();
    for (&v,&w)in rails{
        if v==w||!actual.contains(&canon_edge(v,w)){return Err("not an incident vertex-slide rail".into())}
        let a=Vec3::from_array(*mesh.vertices.get(v as usize).ok_or("invalid slide point index")?);
        let b=Vec3::from_array(*mesh.vertices.get(w as usize).ok_or("invalid slide rail index")?);
        let len=a.distance(b);if !len.is_finite(){return Err("invalid slide rail length".into())}
        frames.insert(v,(a,b,len));
    }
    let factor=if opt.clamp{opt.factor.clamp(0.,1.)}else{opt.factor};
    let active=frames.get(&opt.active_vertex).ok_or("active slide vertex not selected")?;
    let distance=factor*active.2;
    let mut out=mesh.clone();
    for (&v,&(a,b,len))in &frames{
        let q=if !opt.even{a+(b-a)*factor}
        else if len>f32::EPSILON as f64{
            let d=(b-a)/len;if opt.flipped{b-d*distance}else{a+d*distance}
        }else{a};
        let q=q.to_array();if q.iter().any(|x|!x.is_finite()){return Err("nonfinite vert-slide output".into())}
        out.vertices[v as usize]=q;
    }
    out.analytical_source=None;out.recompute_normals();Ok(out)
}
