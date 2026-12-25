//! Consolidate a closed rectangular rectangular-grid chart to one four-sided
//! patch. Checks are geometric and topological, not fixture-dependent.
use super::*;
pub(super) fn chart(input:&Mesh)->Option<Mesh>{
    let f=input.faces.first()?;
    if input.faces.len()<4||input.faces.iter().any(|g|g.vertices.len()!=4||g.material_index!=f.material_index||g.smooth!=f.smooth){return None}
    if input.regions.len()>0{return None}
    let p:Vec<_>=input.vertices.iter().copied().map(Vec3::from_array).collect();let base=p[f.vertices[0]as usize];
    let x=(p[f.vertices[1]as usize]-base).try_normalize()?;let y=(p[f.vertices[3]as usize]-base).try_normalize()?;
    let n=x.cross(y).try_normalize()?;if x.dot(y).abs()>1e-8{return None}
    let mut lo=[f64::INFINITY;2];let mut hi=[f64::NEG_INFINITY;2];
    let xy:Vec<_>=p.iter().map(|&v|{let v=v-base;[x.dot(v),y.dot(v)]}).collect();
    for q in &xy{for j in 0..2{lo[j]=lo[j].min(q[j]);hi[j]=hi[j].max(q[j]);}}
    let width=hi[0]-lo[0];let height=hi[1]-lo[1];let eps=width.max(height)*1e-8;
    if width<=eps||height<=eps||p.iter().any(|&v|n.dot(v-base).abs()>eps){return None}
    let mut edges=BTreeMap::<[u32;2],Vec<(usize,usize)>>::new();
    let mut used=BTreeSet::new();
    for (fi,f) in input.faces.iter().enumerate(){let v=&f.vertices;let q:[u32;4]=v.clone().try_into().ok()?;
        if !oriented(&p,q,n){return None}
        for j in 0..4{let a=v[j];let b=v[(j+1)%4];let [a0,a1]=xy[a as usize];let [b0,b1]=xy[b as usize];
            if (a0-b0).abs()>eps&&(a1-b1).abs()>eps{return None}
            used.insert(a);let ei=edges.entry(canon_edge(a,b)).or_default();if ei.len()>1{return None}
            if let Some(&(of,oj))=ei.first(){if input.faces[of].vertices[oj]!=b{return None}}ei.push((fi,j));
        }}
    if used.len()!=p.len()|| (used.len() as i64)-(edges.len() as i64)+(input.faces.len() as i64)!=1{return None}
    if (input.surface_area()-width*height).abs()>width*height*1e-7{return None}
    let mut boundary=BTreeMap::<u32,usize>::new();let mut length=0.;
    for (&e,inc)in &edges{if inc.len()==1{let [a,b]=e.map(|i|xy[i as usize]);if !(0..2).any(|axis|[lo[axis],hi[axis]].iter().any(|&v|(a[axis]-v).abs()<=eps&&(b[axis]-v).abs()<=eps)){return None}
        *boundary.entry(e[0]).or_default()+=1;*boundary.entry(e[1]).or_default()+=1;length+=p[e[0]as usize].distance(p[e[1]as usize]);
    }else{
        // A texel discontinuity is a real feature. Do not remove its source seam.
        let (f1,j1)=inc[0];let(f2,j2)=inc[1];for uv in &input.uv_layers{
            let l=uv.face_corner_uvs.get(f1)?;let r=uv.face_corner_uvs.get(f2)?;if l.len()!=4||r.len()!=4{return None}
            if (0..2).any(|k| (l[j1][k]-r[(j2+1)%4][k]).abs()>1e-6||(l[(j1+1)%4][k]-r[j2][k]).abs()>1e-6){return None}
        }
    }}
    if boundary.values().any(|&i|i!=2)||(length-2.*(width+height)).abs()>eps*8.{return None}
    let coords=[[lo[0],lo[1]],[hi[0],lo[1]],[hi[0],hi[1]],[lo[0],hi[1]]];let vertices=coords.map(|[u,v]|(base+x*u+y*v).to_array());
    Some(Mesh::new(&input.name,vertices.to_vec(),vec![Face{vertices:vec![0,1,2,3],material_index:f.material_index,smooth:f.smooth}]))
}