// SPDX-License-Identifier: GPL-2.0-or-later
//! Blender BMesh ico primitive. Seed coordinates and UV lattice follow
//! bmo_primitive.cc. BMesh projects split boundary edges before
//! subdividing the intermediate rows of each triangular patch.
#![forbid(unsafe_code)]
use super::{check, face, int, mesh, radial, scalar, F3, P, Primitive, R, U2};
use std::collections::BTreeMap;

const SEED: [F3;12] = [
    [0.,0.,-200.], [144.72,-105.144,-89.443], [-55.277,-170.128,-89.443],
    [-178.885,0.,-89.443], [-55.277,170.128,-89.443], [144.72,105.144,-89.443],
    [55.277,-170.128,89.443], [-144.72,-105.144,89.443], [-144.72,105.144,89.443],
    [55.277,170.128,89.443], [178.885,0.,89.443], [0.,0.,200.],
];
const TRI: [[u32;3];20] = [
    [0,1,2],[1,0,5],[0,2,3],[0,3,4],[0,4,5],
    [1,5,10],[2,1,6],[3,2,7],[4,3,8],[5,4,9],
    [1,10,6],[2,6,7],[3,7,8],[4,8,9],[5,9,10],
    [6,10,11],[7,6,11],[8,7,11],[9,8,11],[10,9,11],
];

// Each UV corner belongs to its face, including the seam and both pole fans.
fn atlas(i:usize)->[U2;3] {
    let x=[0.,0.090910,0.181819,0.272728,0.363637,0.454546,0.545455,
           0.636364,0.727273,0.818182,0.909091,1.];
    let y=[0.,0.157461,0.314921,0.472382];
    let k=[2,4,10,8,6,4,2,10,8,6,2,0,8,6,4,2,0,8,6,4][i];
    let at=|u:usize,v:usize|[x[u],y[v]];
    match i {
        1=>[at(k-1,1),at(k,0),at(k+1,1)],
        0..=4=>[at(k,0),at(k+1,1),at(k-1,1)],
        5..=9=>[at(k-1,1),at(k+1,1),at(k,2)],
        10..=14=>[at(k+1,1),at(k+2,2),at(k,2)],
        _=>[at(k,2),at(k+2,2),at(k+1,3)],
    }
}

fn mix<const N:usize>(a:[f32;N], b:[f32;N], j:usize, n:usize)->[f32;N] {
    let t=j as f32/n as f32;
    std::array::from_fn(|k|a[k]*(1.-t)+b[k]*t)
}

pub(super) fn generate(p:&P, with_uv:bool)->R<Primitive>{
    let radius=scalar(p,"Radius",1.)?.abs();
    let level=int(p,"Subdivisions",1)?.clamp(1,10);
    let n=1usize<<(level-1);
    let square=(n*n) as u64;
    check(10*square+2,30*square,60*square)?;
    let mut pts:Vec<_>=SEED.iter().map(|q|q.map(|v|v*(radius/200.))).collect();
    let mut edges=Vec::with_capacity(30*n*n);
    let mut sides=BTreeMap::new();
    let mut split_edges=Vec::new();
    for [a,b,c] in TRI {
        for [u,v] in [[c,a],[a,b],[b,c]] {
            if sides.contains_key(&(u,v)){continue}
            let mut row=vec![u];
            for j in 1..n {
                row.push(pts.len() as u32);
                pts.push(mix(pts[row[j-1] as usize],pts[v as usize],1,n+1-j));
            }
            row.push(v);
            edges.push([row[n-1],v]);
            split_edges.extend(row.windows(2).take(n-1).map(|w|[w[0],w[1]]));
            sides.insert((u,v),row.clone());
            row.reverse();
            sides.insert((v,u),row);
        }
    }
    edges.extend(split_edges);
    let boundary=pts.len();
    if n>1 { project(&mut pts,radius); }
    let mut triangles=vec![[(0u32,[0f32;2]);3];20];
    for (i,[a,b,c]) in TRI.into_iter().enumerate().rev(){
        let [ua,ub,uc]=atlas(i);
        let mut rows=vec![vec![(c,uc)]];
        for r in 1..=n{
            let l=sides[&(c,a)][r];
            let h=sides[&(c,b)][r];
            let lo=mix(uc,ua,r,n);
            let hi=mix(uc,ub,r,n);
            let mut row=vec![(l,lo)];
            for j in 1..r {
                let idx=if r==n{sides[&(a,b)][j]}else{
                    let idx=pts.len() as u32;
                    pts.push(mix(pts[row[j-1].0 as usize],pts[h as usize],1,r+1-j));
                    idx
                };
                row.push((idx,mix(lo,hi,j,r)));
            }
            row.push((h,hi));
            if r<n{
                edges.push([row[r-1].0,h]);
                edges.extend(row.windows(2).take(r-1).map(|w|[w[0].0,w[1].0]));
                triangles.push([row[0],row[1],rows[r-1][0]]);
            }
            rows.push(row);
        }
        triangles[i]=[rows[n][0],rows[n][1],rows[n-1][0]];
        for r in 1..n{
            for j in 0..r{
                let [l,h]=[rows[r][j],rows[r][j+1]];
                let mid=rows[r+1][j+1];
                edges.extend([[l.0,mid.0],[h.0,mid.0]]);
                triangles.push([l,mid,h]);
                triangles.push([mid,rows[r+1][j+2],h]);
            }
        }
    }
    project(&mut pts[boundary..],radius);
    let uv=with_uv.then(||triangles.iter().flatten().map(|q|q.1).collect());
    let faces=triangles.into_iter().map(|t|face(t.map(|q|q.0))).collect();
    let mut primitive=mesh("IcoSphere",pts,Some(edges),faces,uv)?;
    radial::face_normal_vertices(&mut primitive.mesh)?;
    Ok(primitive)
}

fn project(points:&mut [F3],radius:f32){
    for pt in points{
        let [x,y,z]=*pt;
        let s=x*x+y*y+z*z;
        if s>1e-35{
            let scale=radius/s.sqrt();
            *pt=pt.map(|v|v*scale);
        }
    }
}
