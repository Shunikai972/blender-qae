//! All-quad extraction on a triangle complex by matching oriented convex face pairs.
//! If parity, feature constraints or the bounded search forbid a perfect matching,
//! no partial tessellation is returned; the independent patch strategy remains available.
use super::*;
const NONE:usize=usize::MAX;
fn augment(g:&[Vec<(usize,f64)>],m:&mut[usize],root:usize,steps:&mut usize)->bool{
    let n=g.len();let mut base:Vec<_>=(0..n).collect();let mut parent=vec![NONE;n];let mut used=vec![false;n];
    let mut queue=std::collections::VecDeque::from([root]);used[root]=true;
    while let Some(u)=queue.pop_front(){for &(v,_)in &g[u]{
        if *steps==0{return false}*steps-=1;
        if base[u]==base[v]||m[u]==v{continue}
        if v==root || (m[v]!=NONE&&parent[m[v]]!=NONE){
            let mut seen=vec![false;n];let mut a=u;loop{a=base[a];seen[a]=true;if m[a]==NONE{break}a=parent[m[a]];}
            let mut b=v;loop{b=base[b];if seen[b]{break}if m[b]==NONE{return false}b=parent[m[b]];}
            let mut bloom=vec![false;n];
            for (mut w,mut child)in [(u,v),(v,u)]{while base[w]!=b{
                if m[w]==NONE{return false}bloom[base[w]]=true;bloom[base[m[w]]]=true;
                parent[w]=child;child=m[w];w=parent[m[w]];if w==NONE{return false}
            }}
            for i in 0..n{if bloom[base[i]]{base[i]=b;if !used[i]{queue.push_back(i);used[i]=true;}}}
        }else if parent[v]==NONE{
            parent[v]=u;
            if m[v]==NONE{
                let mut end=v;while end!=NONE{let prev=parent[end];let next=m[prev];m[prev]=end;m[end]=prev;end=next;}
                return true
            }
            used[m[v]]=true;queue.push_back(m[v]);
        }
    }}false
}
pub(super) fn matched_faces(mesh:&Mesh,sharp:bool)->Option<Mesh>{
    let n=mesh.faces.len();if n>16000||mesh.faces.iter().any(|f|f.vertices.len()!=3){return None}
    let pts:Vec<_>=mesh.vertices.iter().copied().map(Vec3::from_array).collect();
    let mut edges=BTreeMap::new();let mut g=vec![Vec::<(usize,f64)>::new();n];let mut qs=BTreeMap::new();let mut priorities=vec![];
    for (i,f)in mesh.faces.iter().enumerate(){for k in 0..3{let(a,b,d)=(f.vertices[k],f.vertices[(k+1)%3],f.vertices[(k+2)%3]);
        if let Some((j,old,c))=edges.insert(canon_edge(a,b),(i,a,d)){
            if old!=b{return None}
            let other=&mesh.faces[j];if f.material_index!=other.material_index||f.smooth!=other.smooth{continue}
            let ni=Vec3::from_array(mesh.face_normals[i]);let nj=Vec3::from_array(mesh.face_normals[j]);
            if (sharp&&ni.dot(nj)<std::f64::consts::FRAC_1_SQRT_2)||ni.dot(nj)<0.{continue}
            let q=[a,c,b,d];let normal=(ni+nj).normalize();if !oriented(&pts,q,normal){continue}
            let lens=q.map(|j|pts[j as usize]);let mut skew:f64=0.;let mut lo=f64::INFINITY;let mut hi=0f64;
            for k in 0..4{let x=lens[(k+1)%4]-lens[k];let y=lens[(k+3)%4]-lens[k];skew=skew.max(x.normalize().dot(y.normalize()).abs());lo=lo.min(x.length());hi=hi.max(x.length());}
            let penalty=skew+0.35*(hi/lo).ln()+1.-ni.dot(nj);
            g[i].push((j,penalty));g[j].push((i,penalty));qs.insert((j,i),q);priorities.push((penalty,j,i));
        }
    }}
    // Isolated triangles are retained; conforming local transition cells handle them.
    let mut m=vec![NONE;n];for es in &mut g{es.sort_by(|x,y|x.1.total_cmp(&y.1).then(x.0.cmp(&y.0)));}
    // First reserve constrained faces; choose best-angle edges among equally constrained endpoints.
    priorities.sort_by(|x,y|{let dx=g[x.1].len().min(g[x.2].len());let dy=g[y.1].len().min(g[y.2].len());dx.cmp(&dy).then(x.0.total_cmp(&y.0)).then(x.1.cmp(&y.1))});
    for (_,i,j)in priorities{if m[i]==NONE&&m[j]==NONE{m[i]=j;m[j]=i;}}
    let mut steps=4_000_000;for i in 0..n{if m[i]==NONE && steps>0 {let _=augment(&g,&mut m,i,&mut steps);}}
    let mut fs=vec![];for(i,&j)in m.iter().enumerate(){if j==NONE{fs.push(mesh.faces[i].clone());}else if i<j{let q=qs.get(&(i,j))?;let f=&mesh.faces[i];fs.push(Face{vertices:q.to_vec(),smooth:f.smooth,material_index:f.material_index});}}
    Some(Mesh::new(&mesh.name,mesh.vertices.clone(),fs))
}