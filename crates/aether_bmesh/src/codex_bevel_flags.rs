//! Edge-domain Boolean layer lineage for bevel, separate from geometry construction.
//! Blender bmesh_bevel.cc:2834-2961 and bmesh_mesh_convert.cc.
use super::{BevVert, MeshKind};
use aether_geometry::{canon_edge,AttributeValues,CustomAttribute,Mesh};
use std::collections::BTreeSet;

/// Propagate existing seam/sharp marks across the intervening profile arcs.
/// When false, original marks still survive on rebuilt edges and strip rails.
/// This controls edge layers only, not UV coordinates or custom loop normals.
#[derive(Clone,Copy,Debug,Default)]
pub struct BevelEdgeDataOptions {
    pub mark_seam:bool,
    pub mark_sharp:bool,
}

fn layer(mesh:&Mesh,name:&str)->Result<Option<BTreeSet<[u32;2]>>,String>{
    let mut found=mesh.custom_attributes.iter().filter(|a| a.name==name && a.domain=="EDGE");
    let Some(a)=found.next() else{return Ok(None)};
    let AttributeValues::Bool(values)=&a.values else{return Err(format!("invalid {name}: expected Bool EDGE layer"))};
    if values.len()!=mesh.edges.len()||found.next().is_some(){return Err(format!("invalid {name} edge-layer length or duplicate"));}
    Ok(Some(mesh.edges.iter().zip(values).filter(|(_,mark)|**mark).map(|(e,_)|canon_edge(e[0],e[1])).collect()))
}

pub(super) struct EdgeData{
    input:[Option<BTreeSet<[u32;2]>>;2],
    output:[BTreeSet<[u32;2]>;2],
    options:BevelEdgeDataOptions,
}
impl EdgeData{
    pub(super) fn from_mesh(mesh:&Mesh,options:BevelEdgeDataOptions)->Result<Self,String>{
        Ok(Self{input:[layer(mesh,"uv_seam")?,layer(mesh,"sharp_edge")?],output:Default::default(),options})
    }
    pub(super) fn copy(&mut self,source:[u32;2],destination:[u32;2]){
        for i in 0..2{
            if self.input[i].as_ref().is_some_and(|s|s.contains(&source)){
                self.output[i].insert(destination);
            }
        }
    }
    pub(super) fn copy_continuous(&mut self,prev:[u32;2],next:[u32;2],dst:[u32;2]){
        for i in 0..2{
            if self.input[i].as_ref().is_some_and(|s|s.contains(&prev)&&s.contains(&next)){
                self.output[i].insert(dst);
            }
        }
    }
    pub(super) fn extend(&mut self,bv:&BevVert,seg:usize){
        // Reference skips terminal triangle fans; open fans are not covered by
        // this circular continuation algorithm.
        if !bv.is_closed_fan || bv.selcount<2 || bv.mesh_kind==MeshKind::TriFan{return}
        let vm=bv.vmesh.as_ref().unwrap();
        let ne=bv.edges.len();let nb=bv.bound.len();
        if nb<2{return}
        for (i,enabled) in [self.options.mark_seam,self.options.mark_sharp].into_iter().enumerate(){
            if !enabled{continue}
            let Some(input)=&self.input[i] else{continue};
            let marked:Vec<_>=bv.edges.iter().map(|e|input.contains(&e.edge_key)).collect();
            // The upstream seam_len/sharp_len slot belongs to the right bound
            // of a marked half-edge. Multiple marks occupying the same slot
            // are assigned in cyclic order rather than accumulated.
            let Some(first)=marked.iter().position(|m|*m) else{continue};
            let mut lengths=vec![0;nb];
            let mut e=first;
            loop{
                let mut next=(e+1)%ne;let mut len=0;
                while !marked[next]&&next!=first{
                    if bv.edges[next].is_bev{len+=1}
                    next=(next+1)%ne;
                }
                if next==e{break}
                if let Some(b)=bv.edges[e].rightv{lengths[b]=len}
                e=next;if e==first{break}
            }
            // The outermost ring consists of actual profile vertex IDs.
            // Missing interior samples do not generate non-existent edges.
            for (b,len) in lengths.into_iter().enumerate(){
                for j in 0..len{
                    let cur=(b+j)%nb;
                    let row:Vec<_>=(0..=seg).filter_map(|k|vm.get_v(cur,0,k)).collect();
                    for p in row.windows(2){if p[0]!=p[1]{self.output[i].insert(canon_edge(p[0],p[1]));}}
                }
            }
        }
    }
    pub(super) fn finish(self,mesh:&mut Mesh){
        for (i,name) in ["uv_seam","sharp_edge"].into_iter().enumerate(){
            if self.input[i].is_none(){continue}
            let marks=mesh.edges.iter().map(|e|self.output[i].contains(e)).collect();
            mesh.custom_attributes.push(CustomAttribute{name:name.to_string(),domain:"EDGE".into(),values:AttributeValues::Bool(marks)});
        }
    }
}

#[cfg(test)]
mod tests{
    use super::*;
    use crate::bevel::{bevel_mesh,BevelParams};
    use aether_math::Vec3;
    #[test]fn rejects_invalid_edge_flag_layer(){
        let mut m=Mesh::create_box("cube",[2.;3]);
        m.custom_attributes.push(CustomAttribute{name:"sharp_edge".into(),domain:"EDGE".into(),values:AttributeValues::Bool(vec![true])});
        assert!(bevel_mesh(&m,&m.edges,&[],BevelParams::default()).is_err());
    }
    #[test]fn bevel_closed_bottom_ring_not_collapsed(){
        let m=Mesh::create_box("cube",[2.;3]);
        let edges:Vec<_>=m.edges.iter().filter(|e|e.iter().all(|&i|m.vertices[i as usize][2]==-1.)).copied().collect();
        let out=bevel_mesh(&m,&edges,&[],BevelParams{offset:0.2,segments:3,..Default::default()}).unwrap();
        assert_eq!((out.vertices.len(),out.faces.len()),(20,18));
        for &[a,b] in &out.edges{
            let d=Vec3::from_array(out.vertices[a as usize]).distance(Vec3::from_array(out.vertices[b as usize]));
            assert!(d>1e-4,"collapsed bevel edge");
        }
    }
}
