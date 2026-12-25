//! Explicit source ancestry for topology edits; interpolation is not spatial nearest-neighbor.
use crate::{Mesh,Face,AttributeValues,CustomAttribute,UvLayer,VertexGroup,ShapeKey,canon_edge};
use std::collections::{BTreeMap,BTreeSet};
use aether_math::Vec3;
#[derive(Clone,Debug)]
pub struct Blend(pub Vec<(usize,f64)>);
impl Blend{
    pub fn one(i:usize)->Self{Self(vec![(i,1.)])}
    pub fn pair(i:usize,j:usize,t:f64)->Self{Self(vec![(i,1.-t),(j,t)])}
    fn checked(&self,n:usize)->bool{!self.0.is_empty()&&self.0.iter().all(|&(i,w)|i<n&&w.is_finite()&&w>=0.)&&(self.0.iter().map(|&(_,w)|w).sum::<f64>()-1.).abs()<1e-8}
    fn interpolate<T>(&self,f:impl Fn(usize)->T)->f64 where T:Into<f64>{self.0.iter().map(|&(i,w)|w*f(i).into()).sum()}
    fn dominant(&self)->usize{self.0.iter().max_by(|a,b|a.1.total_cmp(&b.1).then_with(||b.0.cmp(&a.0))).unwrap().0}
    pub fn position(&self,m:&Mesh)->[f64;3]{std::array::from_fn(|j|self.interpolate(|i|m.vertices[i][j]))}
}
#[derive(Clone,Debug)]pub struct DerivedFace{pub source:usize,pub vertices:Vec<u32>,pub corners:Vec<Blend>}
#[derive(Clone,Debug)]pub struct MeshAncestry{pub point:Vec<Blend>,pub face:Vec<DerivedFace>,pub extra_edges:Vec<[u32;2]>,}
fn values(v:&AttributeValues,refs:&[Option<Blend>],n:usize)->Result<AttributeValues,String>{
    if refs.iter().flatten().any(|b|!b.checked(n)){return Err("invalid interpolation ancestry".into())}
    macro_rules! pick{($v:expr,$zero:expr,$f:expr,$tag:ident)=>{{if $v.len()!=n{return Err("attribute length mismatch".into())}
        AttributeValues::$tag(refs.iter().map(|b|b.as_ref().map_or($zero,$f)).collect())}}}
    Ok(match v{
        AttributeValues::Float(a)=>pick!(a,0.,|b|b.interpolate(|i|a[i])as f32,Float),
        AttributeValues::Vec3(a)=>pick!(a,[0.;3],|b|std::array::from_fn(|j|b.interpolate(|i|a[i][j])as f32),Vec3),
        AttributeValues::Bool(a)=>pick!(a,false,|b|a[b.dominant()],Bool),
        AttributeValues::Int(a)=>pick!(a,0,|b|a[b.dominant()],Int),
    })
}
/// Build only after validating every face and map. Point attributes interpolate,
/// corner data never cross a source face's UV seam; new edges use type-default
/// values when no source edge contains both endpoint origins (Blender BMesh convention).
pub fn rebuild(src:&Mesh,edit:&MeshAncestry)->Result<Mesh,String>{
    if edit.point.len()>1_000_000||edit.face.len()>250_000{return Err("edit budget exceeded".into())}
    if edit.point.iter().any(|x|!x.checked(src.vertices.len())){return Err("point ancestry".into())}
    let mut corner_base=vec![0usize];for f in &src.faces{corner_base.push(corner_base.last().unwrap()+f.vertices.len());}
    let mut global_corner=vec![]; let mut faces=vec![];
    for f in &edit.face{let old=src.faces.get(f.source).ok_or("face ancestry")?;
        if f.vertices.len()<3||f.vertices.len()!=f.corners.len()||f.vertices.iter().any(|&v|v as usize>=edit.point.len())||
            f.vertices.iter().copied().collect::<BTreeSet<_>>().len()!=f.vertices.len()||f.corners.iter().any(|x|!x.checked(old.vertices.len())){return Err("invalid derived face".into())}
        for b in &f.corners{global_corner.push(Some(Blend(b.0.iter().map(|&(j,w)|(j+corner_base[f.source],w)).collect())))}
        faces.push(Face{vertices:f.vertices.clone(),material_index:old.material_index,smooth:old.smooth});
    }
    let mut out=Mesh::new(&src.name,edit.point.iter().map(|b|b.position(src)).collect(),faces);
    let mut edges:BTreeSet<_>=out.edges.iter().copied().collect();
    for &[a,b] in &edit.extra_edges{if a==b||a as usize>=out.vertices.len()||b as usize>=out.vertices.len(){return Err("invalid loose edge".into())}edges.insert(canon_edge(a,b));}
    out.edges=edges.into_iter().collect();out.material_slots=src.material_slots.clone();out.source_precision=src.source_precision;
    let input_edge:BTreeMap<_,_>=src.edges.iter().enumerate().map(|(i,&[a,b])|(canon_edge(a,b),i)).collect();
    let edge_refs:Vec<_>=out.edges.iter().map(|&[a,b]|{
        let origins:BTreeSet<_>=edit.point[a as usize].0.iter().chain(&edit.point[b as usize].0).filter(|(_,w)|*w>1e-12).map(|&(i,_)|i as u32).collect();
        if origins.len()!=2{return None}let v:Vec<_>=origins.into_iter().collect();input_edge.get(&[v[0],v[1]]).copied().map(Blend::one)
    }).collect();
    let point_refs:Vec<_>=edit.point.iter().cloned().map(Some).collect();
    let face_refs:Vec<_>=edit.face.iter().map(|f|Some(Blend::one(f.source))).collect();
    for a in &src.custom_attributes{let (refs,n):(&[Option<Blend>],usize)=match a.domain.as_str(){
        "POINT"=>(&point_refs,src.vertices.len()),"EDGE"=>(&edge_refs,src.edges.len()),"FACE"=>(&face_refs,src.faces.len()),"CORNER"=>(&global_corner,*corner_base.last().unwrap()),_=>return Err("unsupported attribute domain".into())};
        out.custom_attributes.push(CustomAttribute{name:a.name.clone(),domain:a.domain.clone(),values:values(&a.values,refs,n)?});}
    for l in &src.uv_layers{if l.face_corner_uvs.len()!=src.faces.len()||l.face_corner_uvs.iter().zip(&src.faces).any(|(u,f)|u.len()!=f.vertices.len()){return Err("UV ancestry length".into())}
        out.uv_layers.push(UvLayer{name:l.name.clone(),face_corner_uvs:edit.face.iter().map(|f|f.corners.iter().map(|c|std::array::from_fn(|j|c.interpolate(|i|l.face_corner_uvs[f.source][i][j])as f32)).collect()).collect()});}
    for (name,c) in &src.vertex_colors{if c.len()!=src.vertices.len(){return Err("color length".into())}out.vertex_colors.insert(name.clone(),edit.point.iter().map(|x|std::array::from_fn(|j|x.interpolate(|i|c[i][j])as f32)).collect());}
    for g in &src.vertex_groups{let mut w=vec![0f32;src.vertices.len()];for &(i,v) in &g.weights{if i as usize>=w.len()||!v.is_finite(){return Err("invalid vertex group".into())}w[i as usize]=v}
        out.vertex_groups.push(VertexGroup{name:g.name.clone(),weights:edit.point.iter().enumerate().filter_map(|(i,b)|{let x=b.interpolate(|j|w[j])as f32;(x!=0.).then_some((i as u32,x))}).collect()});}
    for key in &src.shape_keys{if key.offsets.len()!=src.vertices.len(){return Err("shape key length".into())}
        out.shape_keys.push(ShapeKey{name:key.name.clone(),value:key.value,offsets:edit.point.iter().map(|b|std::array::from_fn(|j|b.interpolate(|i|key.offsets[i][j]))).collect()});}
    out.regions=src.regions.iter().cloned().map(|mut n|{let old:BTreeSet<_>=n.face_indices.iter().copied().collect();n.face_indices=edit.face.iter().enumerate().filter_map(|(i,f)|old.contains(&(f.source as u32)).then_some(i as u32)).collect();n}).collect();
    if out.vertices.iter().flatten().any(|v|!v.is_finite())||out.faces.iter().enumerate().any(|(i,_)|Vec3::from_array(out.face_normals[i]).length_sq()<0.5){return Err("nonfinite or degenerate derived geometry".into())}
    Ok(out)
}
