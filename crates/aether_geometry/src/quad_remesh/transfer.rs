use super::*;
use crate::{AttributeValues as AV,CustomAttribute,ShapeKey,UvLayer,VertexGroup};
#[derive(Clone,Copy)] struct Sample{ids:[usize;3],w:[f64;3],face:usize,corner:[usize;3]}
fn sample(input:&Mesh,tris:&crate::TriangulatedMesh,bvh:&Bvh,at:Vec3,probe:Vec3)->Result<Sample>{
    let hit=bvh.nearest_point(probe).ok_or_else(||invalid("attribute projection failed"))?;
    let ids=tris.triangles[hit.tri_index as usize].map(|i|i as usize);
    let [a,b,c]=ids.map(|i|Vec3::from_array(input.vertices[i]));
    let nearest=aether_math::closest_point_on_triangle(at,a,b,c);
    let(u,v,x)=(b-a,c-a,nearest-a);let normal=u.cross(v);let d=normal.length_sq();
    if d<=f64::MIN_POSITIVE{return Err(invalid("degenerate projection triangle"))}
    // Orthogonal barycentrics; snap marginal/outside weights at Voronoi boundaries.
    let wb=x.cross(v).dot(normal)/d;let wc=u.cross(x).dot(normal)/d;
    let mut w=[1.-wb-wc,wb,wc].map(|t|t.clamp(0.,1.));let sum=w.iter().sum::<f64>();for t in &mut w{*t/=sum;}
    let face=hit.face_index as usize;
    let corner=ids.map(|v|input.faces[face].vertices.iter().position(|&i|i as usize==v).unwrap());
    Ok(Sample{ids,w,face,corner})
}
fn blend<const N:usize>(v:[[f32;N];3],w:[f64;3])->[f32;N]{std::array::from_fn(|j|(0..3).map(|k|v[k][j]as f64*w[k]).sum::<f64>()as f32)}
pub(super) fn project(input:&Mesh,out:&mut Mesh,bvh:&Bvh)->Result<()>{
    if input.uv_layers.is_empty()&&input.vertex_colors.is_empty()&&input.vertex_groups.is_empty()&&input.shape_keys.is_empty()&&input.custom_attributes.is_empty(){return Ok(())}
    let tris=input.triangulate();let at=|v:&[f64;3]|Vec3::from_array(*v);
    let point:Vec<_>=out.vertices.iter().map(|p|sample(input,&tris,bvh,at(p),at(p))).collect::<Result<_>>()?;
    let n=input.vertices.len();
    for(name,colors)in &input.vertex_colors{
        if colors.len()!=n{return Err(invalid("color length mismatch"))}
        out.vertex_colors.insert(name.clone(),point.iter().map(|s|blend(s.ids.map(|i|colors[i]),s.w)).collect());
    }
    for g in &input.vertex_groups{let mut weights=vec![0f64;n];for &(i,w) in &g.weights{
        if i as usize>=n||!w.is_finite(){return Err(invalid("invalid vertex group"))}weights[i as usize]=w as f64;
    }out.vertex_groups.push(VertexGroup{name:g.name.clone(),weights:point.iter().enumerate().filter_map(|(i,s)|{
        let w=(0..3).map(|j|s.w[j]*weights[s.ids[j]]).sum::<f64>()as f32;(w!=0.).then_some((i as u32,w))}).collect()});}
    for key in &input.shape_keys{if key.offsets.len()!=n{return Err(invalid("shape-key length mismatch"))}
        out.shape_keys.push(ShapeKey{name:key.name.clone(),value:key.value,offsets:point.iter().map(|s|std::array::from_fn(|j|(0..3).map(|k|s.w[k]*key.offsets[s.ids[k]][j]).sum())).collect()});}
    let mut corner=vec![]; let mut face=vec![];
    for f in &out.faces{let mid=f.vertices.iter().map(|&v|at(&out.vertices[v as usize])).fold(Vec3::ZERO,|a,b|a+b)/f.vertices.len()as f64;
        face.push(sample(input,&tris,bvh,mid,mid)?);
        for &v in &f.vertices{let p=at(&out.vertices[v as usize]);corner.push(sample(input,&tris,bvh,p,p+(mid-p)*1e-6)?);}
    }
    for uv in &input.uv_layers{if uv.face_corner_uvs.len()!=input.faces.len()||uv.face_corner_uvs.iter().zip(&input.faces).any(|(u,f)|u.len()!=f.vertices.len()){return Err(invalid("UV loop length mismatch"))}
        let mut i=0;out.uv_layers.push(UvLayer{name:uv.name.clone(),face_corner_uvs:out.faces.iter().map(|f|f.vertices.iter().map(|_|{let s=corner[i];i+=1;blend(s.corner.map(|j|uv.face_corner_uvs[s.face][j]),s.w)}).collect()).collect()});}
    let mut offset=vec![0];for f in &input.faces{offset.push(offset.last().unwrap()+f.vertices.len());}
    // Blender mesh_remesh_voxel.cc::find_nearest_edges: closest source face to
    // destination edge midpoint, then closest actual source-edge midpoint in that polygon.
    let mut edge=vec![];
    if input.custom_attributes.iter().any(|a|a.domain=="EDGE"){
        let source_edges:BTreeMap<_,_>=input.edges.iter().enumerate().map(|(i,&[a,b])|(canon_edge(a,b),i)).collect();
        for &[a,b] in &out.edges{let mid=(at(&out.vertices[a as usize])+at(&out.vertices[b as usize]))*0.5;
            let h=bvh.nearest_point(mid).ok_or_else(||invalid("edge projection failed"))?;let f=&input.faces[h.face_index as usize];let mut best=f64::INFINITY;let mut index=None;
            for k in 0..f.vertices.len(){let v=f.vertices[k];let w=f.vertices[(k+1)%f.vertices.len()];
                let dist=((at(&input.vertices[v as usize])+at(&input.vertices[w as usize]))*0.5).distance_sq(mid);
                if dist<best{best=dist;index=source_edges.get(&canon_edge(v,w)).copied();}}
            let id=index.ok_or_else(||invalid("inconsistent source edge table"))?;
            edge.push(Sample{ids:[id;3],w:[1.,0.,0.],face:h.face_index as usize,corner:[0;3]});
        }
    }
    for a in &input.custom_attributes{
        let (samples,size):(&[Sample],usize)=match a.domain.as_str(){"POINT"=>(&point,n),"EDGE"=>(&edge,input.edges.len()),"FACE"=>(&face,input.faces.len()),"CORNER"=>(&corner,*offset.last().unwrap()),_=>return Err(invalid("unsupported custom attribute domain"))};
        let indices=|s:&Sample|match a.domain.as_str(){"POINT"|"EDGE"=>s.ids,"FACE"=>[s.face;3],_=>s.corner.map(|i|offset[s.face]+i)};
        let closest=|s:&Sample|if s.w[0]>=s.w[1]&&s.w[0]>=s.w[2]{0}else if s.w[1]>=s.w[2]{1}else{2};
        let values=match &a.values{
            AV::Float(v) if v.len()==size=>AV::Float(samples.iter().map(|s|blend(indices(s).map(|i|[v[i]]),s.w)[0]).collect()),
            AV::Vec3(v) if v.len()==size=>AV::Vec3(samples.iter().map(|s|blend(indices(s).map(|i|v[i]),s.w)).collect()),
            AV::Int(v) if v.len()==size=>AV::Int(samples.iter().map(|s|v[indices(s)[closest(s)]]).collect()),
            AV::Bool(v) if v.len()==size=>AV::Bool(samples.iter().map(|s|v[indices(s)[closest(s)]]).collect()),
            _=>return Err(invalid("custom attribute length mismatch")),
        };out.custom_attributes.push(CustomAttribute{name:a.name.clone(),domain:a.domain.clone(),values});
    }
    Ok(())
}