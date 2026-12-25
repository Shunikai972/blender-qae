use super::*;
use crate::AttributeValues;
/// Ear clipping with the polygon's own orientation, projected onto its Newell plane.
fn ears(p:&[Vec3])->Result<Option<Vec<[usize;3]>>>{
    let n=(0..p.len()).fold(Vec3::ZERO,|s,i|s+(p[i]-p[0]).cross(p[(i+1)%p.len()]-p[0])).try_normalize().ok_or_else(||invalid("degenerate polygon"))?;
    let scale=p.iter().map(|&v|v.distance_sq(p[0])).fold(0.,f64::max);let eps=scale*1e-12;
    let orient=|a:usize,b:usize,c:usize|(p[b]-p[a]).cross(p[c]-p[a]).dot(n);
    let len=p.len();if (0..len).all(|j|orient((j+len-1)%len,j,(j+1)%len)>eps){return Ok(None)}
    let mut ring:Vec<_>=(0..len).collect();let mut triangles=vec![];
    while ring.len()>3{let n=ring.len();let mut ear=None;
        for i in 0..n{let(a,b,c)=(ring[(i+n-1)%n],ring[i],ring[(i+1)%n]);if orient(a,b,c)<=eps{continue}
            if !ring.iter().any(|&v|v!=a&&v!=b&&v!=c&&orient(a,b,v)>=-eps&&orient(b,c,v)>=-eps&&orient(c,a,v)>=-eps){
                ear=Some((i,[a,b,c]));break}}
        let Some((i,t))=ear else{return Err(invalid("polygon not simple or no positive ear"))};triangles.push(t);ring.remove(i);
    }
    if orient(ring[0],ring[1],ring[2])<=eps{return Err(invalid("degenerate polygon triangle"))}
    triangles.push([ring[0],ring[1],ring[2]]);Ok(Some(triangles))
}
pub(super) fn simple(input:&Mesh)->Result<Option<Mesh>>{
    let mut changed=false; let mut polys=vec![];
    for(i,f)in input.faces.iter().enumerate(){let v=&f.vertices;
        if !(3..=1024).contains(&v.len()) || v.iter().any(|&i|i as usize>=input.vertices.len())||v.iter().copied().collect::<BTreeSet<_>>().len()!=v.len(){return Err(invalid("invalid polygon or index"))}
        if v.len()>3{let p:Vec<_>=v.iter().map(|&j|Vec3::from_array(input.vertices[j as usize])).collect();
            if let Some(ts)=ears(&p)?{changed=true;for t in ts{polys.push((i,t.to_vec()))}continue}}
        polys.push((i,(0..v.len()).collect()));
    }
    if !changed{return Ok(None)}
    let fs=polys.iter().map(|(i,cs)|{let f=&input.faces[*i];Face{vertices:cs.iter().map(|&c|f.vertices[c]).collect(),material_index:f.material_index,smooth:f.smooth}}).collect();
    let mut m=Mesh::new(&input.name,input.vertices.clone(),fs);
    m.material_slots=input.material_slots.clone();m.vertex_colors=input.vertex_colors.clone();m.vertex_groups=input.vertex_groups.clone();m.shape_keys=input.shape_keys.clone();
    for uv in &input.uv_layers{if uv.face_corner_uvs.len()!=input.faces.len()||uv.face_corner_uvs.iter().zip(&input.faces).any(|(u,f)|u.len()!=f.vertices.len()){return Err(invalid("UV loop length mismatch"))}
        m.uv_layers.push(crate::UvLayer{name:uv.name.clone(),face_corner_uvs:polys.iter().map(|(i,cs)|cs.iter().map(|&j|uv.face_corner_uvs[*i][j]).collect()).collect()});}
    let mut offsets=vec![0];for f in &input.faces{offsets.push(offsets.last().unwrap()+f.vertices.len());}
    for a in &input.custom_attributes{
        let (ix,expected):(Vec<_>,usize)=match a.domain.as_str(){
            "FACE"=>(polys.iter().map(|r|r.0).collect(),input.faces.len()),"CORNER"=>(polys.iter().flat_map(|(i,cs)|cs.iter().map(|&j|offsets[*i]+j)).collect(),*offsets.last().unwrap()),
            "POINT"=>{m.custom_attributes.push(a.clone());continue},_=>return Err(invalid("unsupported tessellation attribute domain"))};
        macro_rules! copy {($v:expr,$ty:ident)=>{{if $v.len()!=expected{return Err(invalid("attribute length mismatch"))} AttributeValues::$ty(ix.iter().map(|&i|$v[i]).collect())}}}
        let mut b=a.clone();b.values=match &a.values{AttributeValues::Float(v)=>copy!(v,Float),AttributeValues::Int(v)=>copy!(v,Int),AttributeValues::Bool(v)=>copy!(v,Bool),AttributeValues::Vec3(v)=>copy!(v,Vec3)};m.custom_attributes.push(b);
    }
    Ok(Some(m))
}
pub(super) fn clip(m:&Mesh,axis:usize)->Result<Mesh>{
    let scale=m.vertices.iter().map(|p|p[axis].abs()).fold(0.,f64::max);
    // Snap coordinates at float32 positional precision before cutting; Blender's mirror
    // bisect itself uses 0.005 local units, deliberately not imposed on tiny meshes.
    let eps=(scale*1e-7).max(f64::MIN_POSITIVE); let mut p=m.vertices.clone();
    for v in &mut p{if v[axis].abs()<eps{v[axis]=0.}}
    let mut cuts=BTreeMap::new();let mut fs=vec![];
    for f in &m.faces{
        let mut ring=vec![];
        for j in 0..f.vertices.len(){let a=f.vertices[j];let b=f.vertices[(j+1)%f.vertices.len()]; let x=p[a as usize][axis];let y=p[b as usize][axis];
            if x>=0.{ring.push(a)}
            if (x>0. && y<0.)||(x<0. && y>0.){let id=*cuts.entry(canon_edge(a,b)).or_insert_with(||{
                let t=x/(x-y);let mut v=std::array::from_fn(|k|p[a as usize][k]+(p[b as usize][k]-p[a as usize][k])*t);v[axis]=0.;let i=p.len() as u32;p.push(v);i});ring.push(id)}
        }
        if ring.len()>=3 && ring.iter().any(|&i|p[i as usize][axis]>0.){fs.push(Face{vertices:ring,smooth:f.smooth,material_index:f.material_index})}
    }
    if fs.is_empty(){return Err(invalid("symmetry positive half empty or coincident"))}Ok(Mesh::new(&m.name,p,fs))
}
pub(super) fn mirror(m:Mesh,axis:usize)->Result<Mesh>{
    // Only an actual boundary may weld. An interior chord/midpoint may lie on
    // the same plane after simplification and must not identify different one-rings.
    let mut inc=BTreeMap::<[u32;2],usize>::new();
    for f in &m.faces{for j in 0..f.vertices.len(){*inc.entry(canon_edge(f.vertices[j],f.vertices[(j+1)%f.vertices.len()])).or_default()+=1;}}
    let mut seam=vec![false;m.vertices.len()];for([a,b],count)in inc{if count==1 && m.vertices[a as usize][axis]==0. && m.vertices[b as usize][axis]==0.{seam[a as usize]=true;seam[b as usize]=true;}}
    let mut p=m.vertices;let n=p.len();let mut ids=Vec::with_capacity(n);
    for j in 0..n{let mut v=p[j];ids.push(if seam[j]{j as u32}else{v[axis]= -v[axis];let id=p.len() as u32;p.push(v);id});}
    if p.len()>MAX_VERTS||m.faces.len()*2>MAX_FACES{return Err(invalid("symmetry exceeds budget"))}
    let mut fs=m.faces;for i in 0..fs.len(){let f=&fs[i];fs.push(Face{vertices:f.vertices.iter().rev().map(|&j|ids[j as usize]).collect(),material_index:f.material_index,smooth:f.smooth});}
    Ok(Mesh::new(m.name,p,fs))
}