//! Dual vertices are local contour loops, rather than one vertex for the whole cell.
//! On ambiguous faces the bilinear saddle determines the pairing. The face is
//! ordered in global cyclic axis order on both sides, including the zero tie.
//! This is not a trilinear interior critical-point solver or OpenVDB VolumeToMesh.
use super::SparseSdfGrid;
use aether_geometry::{Face, Mesh};
use std::collections::BTreeMap;

const NONE: u32 = u32::MAX;

fn key(p: [usize; 3]) -> (usize, usize, usize) { (p[0], p[1], p[2]) }

fn edge(axis: usize, corner: usize) -> usize {
    axis * 4 + ((corner >> ((axis + 1) % 3)) & 1)
        + 2 * ((corner >> ((axis + 2) % 3)) & 1)
}

fn root(parent: &[usize; 12], mut e: usize) -> usize {
    while parent[e] != e { e = parent[e]; }
    e
}

fn join(parent: &mut [usize; 12], a: usize, b: usize) {
    let (a, b) = (root(parent, a), root(parent, b));
    parent[b] = a;
}

pub(super) fn extract(g: &SparseSdfGrid, name: &str, iso: f32) -> Mesh {
    let mut vertices = Vec::new();
    let mut cells = BTreeMap::new();
    if !iso.is_finite() { return Mesh::new(name, vertices, Vec::new()); }
    for &(x,y,z) in g.values.keys() {
        let p = [x,y,z];
        if (0..3).any(|i| p[i] >= g.dims[i].saturating_sub(1)) { continue; }
        let v: [f64;8] = std::array::from_fn(|c| {
            f64::from(g.get(x+(c&1), y+((c>>1)&1), z+((c>>2)&1))) - f64::from(iso)
        });
        if v.iter().any(|a| !a.is_finite()) || v.iter().all(|a| *a >= 0.) || v.iter().all(|a| *a < 0.) { continue; }
        let mut positions = [None;12];
        for axis in 0..3 {
            let bit = 1 << axis;
            for a in 0..8 {
                if a & bit != 0 { continue; }
                let b = a | bit;
                if (v[a] < 0.) == (v[b] < 0.) { continue; }
                let mut pos: [f64;3] = std::array::from_fn(|i| ((a>>i)&1) as f64);
                pos[axis] = v[a] / (v[a] - v[b]);
                positions[edge(axis,a)] = Some(pos);
            }
        }
        let mut parent = std::array::from_fn(|i| i);
        for n in 0..3 {
            let (u,w) = ((n+1)%3,(n+2)%3);
            for s in 0..2 {
                let a = s << n;
                let [b,c,d] = [a|(1<<u), a|(1<<u)|(1<<w), a|(1<<w)];
                let es = [edge(u,a),edge(w,b),edge(u,d),edge(w,a)];
                let mut on = [0;4]; let mut count = 0;
                for &e in &es {
                    if positions[e].is_some() { on[count]=e; count+=1; }
                }
                if count==2 { join(&mut parent,on[0],on[1]); }
                if count==4 {
                    if v[a]*v[c] >= v[b]*v[d] {
                        join(&mut parent,es[0],es[1]); join(&mut parent,es[2],es[3]);
                    } else {
                        join(&mut parent,es[0],es[3]); join(&mut parent,es[1],es[2]);
                    }
                }
            }
        }
        let mut sums = [[0.;3];12]; let mut counts=[0u8;12]; let mut ids=[NONE;12];
        for (e,pos) in positions.iter().enumerate() {
            if let Some(q)=pos {
                let r=root(&parent,e);
                for i in 0..3 { sums[r][i]+=q[i]; }
                counts[r]+=1;
            }
        }
        for r in 0..12 {
            if counts[r]!=0 {
                ids[r] = u32::try_from(vertices.len()).expect("surface vertex index exceeds u32");
                vertices.push(std::array::from_fn(|i|
                    g.origin[i]+g.voxel_size*(p[i] as f64+sums[r][i]/f64::from(counts[r]))));
            }
        }
        let corner_ids: [u32;12] = std::array::from_fn(|e| if positions[e].is_some() {
            ids[root(&parent,e)]
        } else { NONE });
        cells.insert(key(p), corner_ids);
    }
    let mut faces=Vec::new();
    for (&(x,y,z),ids) in &cells {
        let p=[x,y,z];
        for axis in 0..3 {
            let (u,w)=((axis+1)%3,(axis+2)%3);
            if ids[edge(axis,0)]==NONE || p[u]==0 || p[w]==0 { continue; }
            let mut corners=[NONE;4];
            for (i,(a,b)) in [(1,1),(0,1),(0,0),(1,0)].into_iter().enumerate() {
                let mut q=p; q[u]-=a; q[w]-=b;
                if let Some(other)=cells.get(&key(q)) {
                    corners[i]=other[edge(axis,(a<<u)|(b<<w))];
                }
            }
            if corners.contains(&NONE) { continue; }
            if g.get(x,y,z)>=iso { corners.swap(1,3); }
            faces.push(Face{vertices:corners.to_vec(),material_index:0,smooth:true});
        }
    }
    Mesh::new(name,vertices,faces)
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_core::Certainty;
    fn grid(d:[usize;3],f:impl Fn([usize;3])->f32)->SparseSdfGrid {
        let mut g=SparseSdfGrid{voxel_size:0.5,origin:[7.,-4.,2.],dims:d,values:BTreeMap::new(),sign_certainty:Certainty::Exact};
        for x in 0..d[0] { for y in 0..d[1] { for z in 0..d[2] {
            g.values.insert((x,y,z),f([x,y,z]));
        }}}
        g
    }
    #[test] fn clipped_planes_keep_first_slice_and_winding() {
        for axis in 0..3 { for sign in [1.0,-1.] {
            let g=grid([3;3],|p| sign*(p[axis] as f32-0.25));
            let m=g.extract_surface_nets("plane",0.);
            assert_eq!((m.vertices.len(),m.faces.len()),(4,1));
            let u=(axis+1)%3; let w=(axis+2)%3;
            let vs=&m.faces[0].vertices;
            let [a,b,c]=[vs[0],vs[1],vs[2]].map(|i|m.vertices[i as usize]);
            assert!(((b[u]-a[u])*(c[w]-a[w])-(b[w]-a[w])*(c[u]-a[u]))*f64::from(sign)>0.);
            for p in m.vertices {assert_eq!(p[axis],g.origin[axis]+0.125);}
        }}
    }
    #[test] fn separate_corner_components_remain_manifold() {
        use std::collections::BTreeSet;
        for second in [[2,2,2],[2,2,1]] {
            let g=grid([4;3],|p| if p==[1;3] || p==second {-1.}else{2.});
            let m=g.extract_surface_nets("disconnected",0.);
            assert_eq!((m.vertices.len(),m.faces.len()),(16,12));
            let mut edges=BTreeMap::new(); let mut adj=vec![BTreeSet::new();16];
            for f in &m.faces {
                for (i,&a) in f.vertices.iter().enumerate(){ let b=f.vertices[(i+1)%4];
                    *edges.entry((a.min(b),a.max(b))).or_insert(0)+=1;
                    adj[a as usize].insert(b); adj[b as usize].insert(a);
                }
            }
            assert!(edges.values().all(|&n|n==2));
            let mut stack=vec![0u32]; let mut seen=BTreeSet::new();
            while let Some(i)=stack.pop(){if seen.insert(i){stack.extend(&adj[i as usize]);}}
            assert_eq!(seen.len(),8);
        }
    }
    #[test] fn missing_samples_do_not_invent_boundary_values() {
        let mut g=grid([3;3],|p|p[0] as f32-0.25);
        g.values.remove(&(0,0,0));
        let m=g.extract_surface_nets("clipped",0.);
        assert_eq!((m.vertices.len(),m.faces.len()),(3,0));
    }
}
