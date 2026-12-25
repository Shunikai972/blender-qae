//! Conforming local polygon transitions. Odd-sided faces are connected in the dual
//! graph; only edges on a parity path gain a midpoint. No hanging nodes are admitted.
use super::*;
use std::collections::VecDeque;
fn emit(points:&[Vec3],q:[u32;4],normal:Vec3,faces:&mut Vec<Face>,source:&Face)->bool{
    if !oriented(points,q,normal)||faces.len()>=MAX_FACES{return false}
    faces.push(Face{vertices:q.to_vec(),material_index:source.material_index,smooth:source.smooth});true
}
fn add(p:&mut Vec<Vec3>,v:Vec3)->Option<u32>{let id=u32::try_from(p.len()).ok()?;if p.len()>=MAX_VERTS{return None}p.push(v);Some(id)}
pub(super) fn quads(m:&Mesh)->Option<Mesh>{
    let nf=m.faces.len();if nf>16000{return None}
    let mut inc=BTreeMap::<[u32;2],Vec<usize>>::new();let mut odd=BTreeSet::new();
    for(i,f)in m.faces.iter().enumerate(){if f.vertices.len()%2==1{odd.insert(i);}
        for j in 0..f.vertices.len(){let e=canon_edge(f.vertices[j],f.vertices[(j+1)%f.vertices.len()]);inc.entry(e).or_default().push(i);}
    }
    let mut near=vec![Vec::<(usize,[u32;2])>::new();nf];let mut borders=vec![vec![];nf];
    for (&e,fs) in &inc{match fs.as_slice(){[a,b]=>{near[*a].push((*b,e));near[*b].push((*a,e));},[a]=>borders[*a].push(e),_=>return None}}
    let mut split=BTreeSet::new();let mut steps=2_000_000;
    while let Some(&start)=odd.first(){
        odd.remove(&start);
        let mut parent=std::collections::BTreeMap::<usize,(usize,[u32;2])>::new();
        parent.insert(start,(start,[0;2]));let mut work=VecDeque::from([start]);let mut target=None;
        while let Some(f)=work.pop_front(){
            if steps==0{return None}steps-=1;
            if f!=start&&odd.contains(&f){target=Some((f,None));break}
            if let Some(&e)=borders[f].first(){target=Some((f,Some(e)));break}
            for &(j,e)in &near[f]{if let std::collections::btree_map::Entry::Vacant(k)=parent.entry(j){k.insert((f,e));work.push_back(j);}}
        }
        let(mut end,boundary)=target?;if let Some(e)=boundary{if !split.insert(e){split.remove(&e);}}else{odd.remove(&end);}
        while end!=start{let(prev,e)=parent[&end];if !split.insert(e){split.remove(&e);}end=prev;}
    }
    let mut pts:Vec<_>=m.vertices.iter().copied().map(Vec3::from_array).collect();let mut mids=BTreeMap::new();
    for &[a,b]in &split{let mid=(pts[a as usize]+pts[b as usize])*0.5;let id=add(&mut pts,mid)?;mids.insert([a,b],id);}
    let mut out=vec![];
    for (fi,f)in m.faces.iter().enumerate(){
        let normal=Vec3::from_array(m.face_normals[fi]);
        let mut ring=vec![];let mut edge_mid=vec![];
        for (j,&a)in f.vertices.iter().enumerate(){ring.push(a);let mid=mids.get(&canon_edge(a,f.vertices[(j+1)%f.vertices.len()])).copied();
            edge_mid.push(mid);if let Some(i)=mid{ring.push(i)}}
        if ring.len()%2!=0{return None}
        let center=f.vertices.iter().map(|&i|pts[i as usize]).fold(Vec3::ZERO,|a,b|a+b)/f.vertices.len() as f64;
        if edge_mid.iter().all(Option::is_some){
            let c=add(&mut pts,center)?;
            for(j,&a)in f.vertices.iter().enumerate(){let n=f.vertices.len();
                if !emit(&pts,[a,edge_mid[j]?,c,edge_mid[(j+n-1)%n]?],normal,&mut out,f){return None}}
            continue;
        }
        // Cut convex quad ears; in particular this turns two opposite split edges of
        // a four-sided polygon into exactly two quads, keeping adjoining rows intact.
        while ring.len()>4{
            let n=ring.len();let mut best=None;let mut score=f64::INFINITY;
            for k in 0..n{let q=std::array::from_fn(|j|ring[(k+j)%n]);
                if !oriented(&pts,q,normal){continue}
                let a=pts[q[0]as usize];let b=pts[q[3]as usize];
                let left=pts[ring[(k+n-1)%n]as usize];let right=pts[ring[(k+4)%n]as usize];
                if (b-a).cross(left-a).dot(normal)<=1e-14 || (right-b).cross(a-b).dot(normal)<=1e-14{continue}
                let lens:[f64;4]=std::array::from_fn(|j|pts[q[j]as usize].distance(pts[q[(j+1)%4]as usize]));
                let cost=lens.into_iter().fold(0.,f64::max)/lens.into_iter().fold(f64::INFINITY,f64::min);
                if cost<score{score=cost;best=Some((k,q))}
            }
            let Some((k,q))=best else{break};if !emit(&pts,q,normal,&mut out,f){return None}
            ring.rotate_left(k);ring.drain(1..3);
        }
        if ring.len()==4&&emit(&pts,[ring[0],ring[1],ring[2],ring[3]],normal,&mut out,f){continue}
        // A triangle with just one conforming split has four boundary vertices but
        // one flat corner. Inset a strictly convex inner ring instead of emitting a
        // degenerate quad, displacing the shared boundary, or refining its neighbors.
        let n=ring.len();let mid=ring.iter().map(|&j|pts[j as usize]).fold(Vec3::ZERO,|a,b|a+b)/n as f64;
        let mut inner=vec![];
        for k in 0..n{let v=pts[ring[k]as usize]*0.55+(pts[ring[(k+n-1)%n]as usize]+pts[ring[(k+1)%n]as usize])*0.1+mid*0.25;
            inner.push(add(&mut pts,v)?);}
        for k in 0..n{let j=(k+1)%n;if !emit(&pts,[ring[k],ring[j],inner[j],inner[k]],normal,&mut out,f){return None}}
        for k in (1..n-2).step_by(2){if !emit(&pts,[inner[0],inner[k],inner[k+1],inner[k+2]],normal,&mut out,f){return None}}
    }
    if out.is_empty(){return None}Some(Mesh::new(&m.name,pts.into_iter().map(Vec3::to_array).collect(),out))
}
#[cfg(test)]
mod tests{
    use super::*;
    #[test]fn local_transition_does_not_refine_an_entire_street_of_quads(){
        let mut p=vec![]; for y in 0..2{for i in 0..7{p.push([i as f64,y as f64,0.])}}
        let mk=|v:Vec<u32>|Face{vertices:v,material_index:0,smooth:true};
        let mut fs=vec![mk(vec![0,1,8]),mk(vec![0,8,7])];
        for i in 1..6{fs.push(mk(vec![i,i+1,i+8,i+7]));}
        let input=Mesh::new("transition",p,fs);let out=quads(&input).expect("mixed convex strip");
        assert!(out.faces.iter().all(|f| f.vertices.len()==4));
        assert!(out.faces.iter().any(|f|f.vertices==vec![5,6,13,12]));
        assert_eq!(out.vertices.len() as i64-out.edges.len() as i64+out.faces.len() as i64,1);
        assert!(out.face_normals.iter().all(|f|f[2]>0.999999));
        assert!((out.surface_area()-6.).abs()<1e-10);
    }
}
