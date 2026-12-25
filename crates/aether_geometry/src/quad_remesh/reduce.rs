//! Batched Garland-Heckbert quadrics. Independent closed one-rings per batch.
use super::*;
type Tri = ([u32;3],usize);
type Q = [f64;10];
const IJ:[(usize,usize);10]=[(0,0),(0,1),(0,2),(0,3),(1,1),(1,2),(1,3),(2,2),(2,3),(3,3)];
fn evaluate(q:&Q,p:Vec3)->f64{
    let x=[p.x,p.y,p.z,1.];
    IJ.iter().enumerate().map(|(i,&(j,k))|q[i]*x[j]*x[k]*if j==k{1.}else{2.}).sum::<f64>().max(0.)
}
fn optimum(q:&Q)->Option<Vec3>{
    let a=Vec3::new(q[0],q[1],q[2]); let b=Vec3::new(q[1],q[4],q[5]); let c=Vec3::new(q[2],q[5],q[7]);
    let det=a.dot(b.cross(c)); if det.abs()<=1e-10*a.length()*b.length()*c.length(){return None}
    Some((b.cross(c)*(-q[3])+c.cross(a)*(-q[6])+a.cross(b)*(-q[8]))/det)
}
fn normal(p:&[Vec3],t:[u32;3])->Vec3{let [a,b,c]=t.map(|i|p[i as usize]);(b-a).cross(c-a)}
pub(super) fn reduce(source:&Mesh,opt:QuadOptions,goal:usize,sym:[bool;3])->Result<Mesh>{reduce_impl(source,opt,goal,sym,false)}
pub(super) fn reduce_oriented(source:&Mesh,opt:QuadOptions,goal:usize,sym:[bool;3])->Result<Mesh>{reduce_impl(source,opt,goal,sym,true)}
fn reduce_impl(source:&Mesh,opt:QuadOptions,goal:usize,sym:[bool;3],guard:bool)->Result<Mesh>{
    let surface=guard.then(||Bvh::from_mesh(source));
    let src=source.triangulate();
    let mut tris:Vec<Tri>=src.triangles.into_iter().zip(src.source_face.into_iter().map(|f| f as usize)).collect();
    let mut p:Vec<_>=source.vertices.iter().copied().map(Vec3::from_array).collect();
    let mut q=vec![[0.;10];p.len()];
    for &(t,_) in &tris {
        let n=normal(&p,t); let area=n.length()*0.5; let n=n.try_normalize().ok_or_else(||invalid("degenerate input triangle"))?;
        let pl=[n.x,n.y,n.z,-n.dot(p[t[0] as usize])];
        for v in t { for(i,(j,k))in IJ.into_iter().enumerate(){q[v as usize][i]+=area*pl[j]*pl[k];}}
    }
    let goal=goal.max(1);
    let mut features=BTreeSet::<[u32;2]>::new();let mut first=true;
    while tris.len()>goal {
        let mut edges=BTreeMap::<[u32;2],Vec<(usize,u32)>>::new();
        let mut incident=vec![Vec::<usize>::new();p.len()];
        let mut links=vec![BTreeSet::new();p.len()];
        let mut normals=Vec::with_capacity(tris.len());
        let mut keys=BTreeSet::new();
        for (i,&(t,_)) in tris.iter().enumerate() {
            let mut k=t;k.sort_unstable();if !keys.insert(k){return Err(invalid("duplicate triangles"))}
            normals.push(normal(&p,t).normalize());
            for j in 0..3{let (a,b)=(t[j],t[(j+1)%3]); incident[a as usize].push(i);
                links[a as usize].insert(b);links[b as usize].insert(a);
                let pair=edges.entry(canon_edge(a,b)).or_default();
                if pair.len()==2||pair.first().is_some_and(|&(_,start)|start==a){return Err(invalid("non-manifold edge or inconsistent winding"))}
                pair.push((i,a));
            }
        }
        let mut boundary=vec![false;p.len()]; let mut ridge=vec![Vec::<u32>::new();p.len()];
        for (&[a,b],list) in &edges {
            if list.len()==1 { boundary[a as usize]=true;boundary[b as usize]=true; }
            if first && list.len()==2 && (source.faces[tris[list[0].0].1].material_index!=source.faces[tris[list[1].0].1].material_index ||
                (opt.preserve_sharp && normals[list[0].0].dot(normals[list[1].0])<std::f64::consts::FRAC_1_SQRT_2)) {features.insert([a,b]);}
            if features.contains(&[a,b]){ridge[a as usize].push(b);ridge[b as usize].push(a);}
        }
        first=false;
        let corner=|v:usize|{let ns=&ridge[v];if ns.len()!=2{return !ns.is_empty()}
            let d=(p[ns[0]as usize]-p[v]).normalize();let e=(p[ns[1]as usize]-p[v]).normalize();d.dot(e)>-0.8};
        let mut queue=Vec::new();
        for (&[a,b],pair) in &edges {
            let (ai,bi)=(a as usize,b as usize);
            if sym.contains(&true)&&boundary[ai]!=boundary[bi]{continue}
            let on_feature=features.contains(&[a,b]);
            if (!ridge[ai].is_empty() && !ridge[bi].is_empty() && !on_feature)
              || (boundary[ai] && boundary[bi] && (opt.preserve_boundary || pair.len()!=1)){continue}
            let fixed_a=corner(ai)||boundary[ai]||(!ridge[ai].is_empty()&&!on_feature);
            let fixed_b=corner(bi)||boundary[bi]||(!ridge[bi].is_empty()&&!on_feature);
            if fixed_a&&fixed_b{continue}
            let common=links[ai].intersection(&links[bi]).count();
            if common!=pair.len(){continue}
            let total:Q=std::array::from_fn(|i|q[ai][i]+q[bi][i]);
            let (pa,pb)=(p[ai],p[bi]);let mid=(pa+pb)*0.5;
            let position=if fixed_a&&!fixed_b{pa}else if fixed_b&&!fixed_a{pb}else{
                let mut candidates=vec![mid,pa,pb];
                if !fixed_a && !fixed_b && !on_feature { if let Some(o)=optimum(&total){
                    if o.distance_sq(mid)<=pa.distance_sq(pb){candidates.push(o)}
                }}
                candidates.into_iter().min_by(|x,y|evaluate(&total,*x).total_cmp(&evaluate(&total,*y))).unwrap()
            };
            if (0..3).any(|axis|sym[axis]&&position.to_array()[axis]<0.){continue}
            let length=pa.distance_sq(pb);
            // Equal-cost flat areas reduce short edges first.
            queue.push((evaluate(&total,position),length,a,b,position,pair.len()));
        }
        queue.sort_by(|x,y|x.0.total_cmp(&y.0).then_with(||x.1.total_cmp(&y.1)).then(x.2.cmp(&y.2)).then(x.3.cmp(&y.3)));
        let mut claimed=vec![false;p.len()];let mut map:Vec<_>=(0..p.len() as u32).collect();
        let mut removed=0;
        for (_,_,a,b,pos,count)in queue{
            if tris.len()-removed<=goal{break}
            let (ai,bi)=(a as usize,b as usize);
            if claimed[ai] || claimed[bi] || links[ai].iter().chain(&links[bi]).any(|&v|claimed[v as usize]){continue}
            // Check every surviving triangle, also guarding tetrahedra (full simplicial link condition).
            let mut local=BTreeSet::new();let mut ok=true;
            for &fi in incident[ai].iter().chain(&incident[bi]){
                let t=tris[fi].0;if t.contains(&a)&&t.contains(&b){continue}
                let nt=t.map(|i|if i==b{a}else{i});
                let mut k=nt;k.sort_unstable();if !local.insert(k){ok=false;break}
                let [x,y,z]=nt.map(|i|if i==a{pos}else{p[i as usize]});
                let n=(y-x).cross(z-x);if n.dot(normals[fi])<=1e-8*n.length() || n.length_sq()<1e-24*normal(&p,t).length_sq(){ok=false;break}
                // Local relative checks alone permit cumulative winding drift.
                // A reference orientation constraint at the *current* triangle center
                // rejects a collapse onto the opposite side of curved/thin geometry.
                if let Some(tree)=&surface{
                    let Some(hit)=tree.nearest_point((x+y+z)/3.)else{ok=false;break};
                    let source_normal=orientation_w2::newell(source,hit.face_index as usize);
                    if n.dot(source_normal)<0.05*n.length(){ok=false;break}
                }
            }
            if !ok||local.is_empty(){continue}
            claimed[ai]=true;claimed[bi]=true;
            for &i in links[ai].iter().chain(&links[bi]){claimed[i as usize]=true}
            map[bi]=a;p[ai]=pos;q[ai]=std::array::from_fn(|i|q[ai][i]+q[bi][i]);removed+=count;
        }
        if removed==0{break}
        features=features.into_iter().filter_map(|[u,v]|{let edge=canon_edge(map[u as usize],map[v as usize]);(edge[0]!=edge[1]).then_some(edge)}).collect();
        for (t,_) in &mut tris {*t=t.map(|i|map[i as usize]);}
        tris.retain(|(t,_)|t[0]!=t[1] && t[1]!=t[2] && t[2]!=t[0]);
    }
    let mut ix=BTreeMap::new();let mut vp=vec![];
    let fs=tris.into_iter().map(|(t,fi)|{let f=&source.faces[fi];
        Face{vertices:t.into_iter().map(|i|*ix.entry(i).or_insert_with(||{let j=vp.len()as u32;vp.push(p[i as usize].to_array());j})).collect(),material_index:f.material_index,smooth:f.smooth}}).collect();
    Ok(Mesh::new(&source.name,vp,fs))
}