//! Close a BSP T-junction only if a real, oppositely-oriented boundary chain
//! already partitions the same segment. No coordinate welding or hole filling.
use aether_geometry::Mesh;
use aether_math::Vec3;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) fn repair_boolean_seams(mut result: Mesh) -> Mesh {
    // The current BSP kernel produces polygon geometry without corner data.
    // Do not reinterpret custom attributes or UV layers if its contract evolves.
    if !result.custom_attributes.is_empty() || !result.uv_layers.is_empty() { return result; }
    let count=result.faces.iter().try_fold(0usize,|x,f|x.checked_add(f.vertices.len()));
    if count.is_none_or(|x|x>1_000_000) {return result;}
    let canonical=|a:u32,b:u32|(a.min(b),a.max(b));
    let mut incidences=BTreeMap::new();
    for f in &result.faces {
        for (&a,&b) in f.vertices.iter().zip(f.vertices.iter().cycle().skip(1)) {
            if a==b || a as usize>=result.vertices.len() || b as usize>=result.vertices.len(){return result;}
            *incidences.entry(canonical(a,b)).or_insert(0_u32)+=1;
        }
    }
    let mut outgoing:BTreeMap<u32,Vec<u32>>=BTreeMap::new();
    for f in &result.faces {
        for (&a,&b) in f.vertices.iter().zip(f.vertices.iter().cycle().skip(1)) {
            if incidences[&canonical(a,b)]==1 {outgoing.entry(a).or_default().push(b);}
        }
    }
    if outgoing.is_empty() {return result;}
    let pos=|i:u32|Vec3::from_array(result.vertices[i as usize]);
    let mut replacements=BTreeMap::new();
    let mut work=0usize;
    for (&a,targets) in &outgoing {
        for &b in targets {
            let origin=pos(a);let dir=pos(b)-origin;let length=dir.length();
            if !length.is_finite() || length<=1e-12 {continue;}
            let unit=dir/length;let tol=1e-9+length*1e-9;
            let mut end=b;let mut limit=length;let mut chain=Vec::new();
            while end!=a {
                let Some(next)=outgoing.get(&end) else{break;};
                let mut candidate=None;
                for &i in next {
                    work+=1;if work>4_000_000{return result;}
                    let v=pos(i)-origin;let t=v.dot(unit);
                    if t>=-tol && t<limit-tol && (v-unit*t).length()<=tol {
                        if candidate.is_some(){candidate=None;break;}
                        candidate=Some((i,t));
                    }
                }
                let Some((i,t))=candidate else{break;};
                end=i;limit=t;if i!=a {chain.push(i);}
            }
            if end==a && !chain.is_empty(){chain.reverse();replacements.insert((a,b),chain);}
        }
    }
    if replacements.is_empty(){return result;}
    let mut changed=false;
    for face in &mut result.faces {
        if !face.vertices.iter().zip(face.vertices.iter().cycle().skip(1)).any(|(&a,&b)|replacements.contains_key(&(a,b))) {continue;}
        let mut exists:BTreeSet<_>=face.vertices.iter().copied().collect();
        let mut valid=true;let mut vertices=Vec::new();
        for (&a,&b) in face.vertices.iter().zip(face.vertices.iter().cycle().skip(1)){
            vertices.push(a);
            if let Some(chain)=replacements.get(&(a,b)){for &v in chain{
                if !exists.insert(v){valid=false;break;}vertices.push(v);
            }}
            if !valid{break;}
        }
        if valid {face.vertices=vertices;changed=true;}
    }
    if changed {
        // A fresh mesh derives the subdivided edge topology and normals; the
        // BSP's own per-face flags and all point/face-level metadata stay intact.
        let rebuilt=Mesh::new(&result.name,std::mem::take(&mut result.vertices),std::mem::take(&mut result.faces));
        result.vertices=rebuilt.vertices;result.faces=rebuilt.faces;result.edges=rebuilt.edges;
        result.face_normals=rebuilt.face_normals;result.vertex_normals=rebuilt.vertex_normals;
    }
    result
}
