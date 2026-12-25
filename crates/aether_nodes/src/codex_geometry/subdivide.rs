//! Simple linear subdivision. Unlike Catmull-Clark the old positions are fixed.
use aether_geometry::{AttributeValues as A,CustomAttribute,Face,Mesh,UvLayer};
use aether_math::Vec3;
use crate::CatalogValue as V;
use std::collections::{BTreeMap,BTreeSet};
use std::sync::Arc;
#[derive(Clone)]
enum Source{One(usize),Pair([usize;2]),Group(Arc<[usize]>)}
impl Source{
    fn ids(&self)->&[usize]{match self{Self::One(i)=>std::slice::from_ref(i),Self::Pair(ab)=>ab,Self::Group(x)=>x}}
    fn avg(&self,f:impl Fn(usize)->f64)->f64{let ids=self.ids();ids.iter().map(|&i|f(i)).sum::<f64>()/ids.len() as f64}
}
fn attr(a:&A,s:&[Source])->Result<A,&'static str>{
    macro_rules! read{($v:expr,$kind:ident,$f:expr)=>{{
        let d=$v;let mut r=Vec::with_capacity(s.len());for st in s{
            if st.ids().iter().any(|&i|i>=d.len()){return Err("invalid attribute cardinality")}
            r.push(if let Source::One(i)=st{d[*i]}else{($f)(st,d)});
        }A::$kind(r)
    }}}
    Ok(match a{
        A::Float(v)=>read!(v,Float,|st:&Source,d:&Vec<f32>|st.avg(|i|d[i] as f64) as f32),
        A::Int(v)=>read!(v,Int,|st:&Source,d:&Vec<i32>|st.avg(|i|d[i] as f64).round() as i32),
        A::Bool(v)=>read!(v,Bool,|st:&Source,d:&Vec<bool>|st.avg(|i|d[i] as u8 as f64)>=0.5),
        A::Vec3(v)=>read!(v,Vec3,|st:&Source,d:&Vec<[f32;3]>|std::array::from_fn(|k|st.avg(|i|d[i][k] as f64) as f32))
    })
}
fn once(m:&Mesh)->Result<Mesh,&'static str>{
    let n=m.vertices.len();let corners=m.faces.iter().try_fold(0usize,|x,f|x.checked_add(f.vertices.len())).ok_or("subdivision size overflow")?;
    if n.checked_add(m.edges.len()).and_then(|x|x.checked_add(m.faces.len())).is_none_or(|x|x>1_000_000)||corners>250_000{return Err("simple subdivision budget exceeded")}
    let valid=|id:u32|(id as usize)<n;
    if m.faces.iter().any(|f|f.vertices.len()<3||!f.vertices.iter().copied().all(valid))||m.edges.iter().any(|e|e[0]==e[1]||!e.iter().copied().all(valid)){return Err("invalid subdivision topology")}
    let key=|a:u32,b:u32|if a<b{[a,b]}else{[b,a]};
    let mut mids=BTreeMap::new();let mut srcp:Vec<_>=(0..n).map(Source::One).collect();
    for &[a,b] in &m.edges{let next=srcp.len() as u32;if mids.insert(key(a,b),next).is_some(){return Err("duplicate edge")}
        srcp.push(Source::Pair([a as usize,b as usize]));}
    let mut sc=vec![];let mut sf=vec![];let mut fs=vec![];let mut c0=0;let mut used=BTreeSet::new();
    for(fi,f)in m.faces.iter().enumerate(){let v=&f.vertices;let k=v.len();
        let center=srcp.len() as u32;srcp.push(Source::Group(v.iter().map(|&i|i as usize).collect::<Vec<_>>().into()));
        let face_corners=Source::Group((c0..c0+k).collect::<Vec<_>>().into());
        for j in 0..k{let next=(j+1)%k;let prev=(j+k-1)%k;let e=key(v[j],v[next]);let pe=key(v[prev],v[j]);
            used.insert(e);let mid=*mids.get(&e).ok_or("missing polygon edge")?;let pm=*mids.get(&pe).ok_or("missing polygon edge")?;
            fs.push(Face{vertices:vec![v[j],mid,center,pm],smooth:f.smooth,material_index:f.material_index});
            sf.push(Source::One(fi));sc.extend([Source::One(c0+j),Source::Pair([c0+j,c0+next]),face_corners.clone(),Source::Pair([c0+prev,c0+j])]);
        }c0+=k;
    }
    let vertices=srcp.iter().map(|st|std::array::from_fn(|k|st.avg(|i|m.vertices[i][k]))).collect();
    let mut out=Mesh::new(&m.name,vertices,fs);out.material_slots=m.material_slots.clone();out.source_precision=m.source_precision;
    for &[a,b] in &m.edges{let e=key(a,b);if !used.contains(&e){let mid=mids[&e];out.edges.extend([[a,mid],[mid,b]]);}}
    for a in &m.custom_attributes{
        let refs=match a.domain.as_str(){"POINT"=>&srcp,"FACE"=>&sf,"CORNER"=>&sc,_=>return Err("edge/custom subdivision domain not yet supported")};
        out.custom_attributes.push(CustomAttribute{name:a.name.clone(),domain:a.domain.clone(),values:attr(&a.values,refs)?});
    }
    for uv in &m.uv_layers{if uv.face_corner_uvs.len()!=m.faces.len()||uv.face_corner_uvs.iter().zip(&m.faces).any(|(x,f)|x.len()!=f.vertices.len()){return Err("invalid UV topology")}
        let flat:Vec<_>=uv.face_corner_uvs.iter().flatten().copied().collect();
        let face_corner_uvs=sc.chunks_exact(4).map(|row|row.iter().map(|s|std::array::from_fn(|k|s.avg(|i|flat[i][k] as f64) as f32)).collect()).collect();
        out.uv_layers.push(UvLayer{name:uv.name.clone(),face_corner_uvs});
    }
    for(name,c)in &m.vertex_colors{if c.len()!=n{return Err("invalid vertex colors")}out.vertex_colors.insert(name.clone(),srcp.iter().map(|s|std::array::from_fn(|k|s.avg(|i|c[i][k] as f64) as f32)).collect());}
    for key in &m.shape_keys{if key.offsets.len()!=n{return Err("invalid shape key")}let mut k=key.clone();k.offsets=srcp.iter().map(|s|std::array::from_fn(|k|s.avg(|i|key.offsets[i][k]))).collect();out.shape_keys.push(k);}
    for g in &m.vertex_groups{let wg:BTreeMap<_,_>=g.weights.iter().copied().collect();let mut group=g.clone();
        group.weights=srcp.iter().enumerate().filter_map(|(i,s)|{let w=s.avg(|j|*wg.get(&(j as u32)).unwrap_or(&0.) as f64) as f32;(w!=0.).then_some((i as u32,w))}).collect();out.vertex_groups.push(group);}
    for r in &m.regions{let old:BTreeSet<_>=r.face_indices.iter().copied().collect();let mut region=r.clone();region.face_indices=sf.iter().enumerate().filter_map(|(i,s)|old.contains(&(s.ids()[0] as u32)).then_some(i as u32)).collect();out.regions.push(region);}
    if out.vertices.iter().any(|p|!Vec3::from_array(*p).length().is_finite()){return Err("invalid subdivided position")}
    Ok(out)
}
pub(crate) fn simple_subdivide(m:&Mesh,level:i64)->V{
    if level>=16{return V::InvalidInput("subdivision level too large".into())}
    let mut out=m.clone();for _ in 0..level.max(0){out=match once(&out){Ok(x)=>x,Err(e)=>return V::InvalidInput(e.into())};}V::Geometry(out)
}

