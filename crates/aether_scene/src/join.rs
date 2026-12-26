//! Object Join for explicit mesh source datablocks. Preserves raw loose edges and
//! typed same-domain attributes and base-relative shape key offsets; unsupported cross-domain promotions
//! fail transactionally instead of silently dropping data. No modifier baking.
use crate::{Scene,SceneObject};
use aether_core::{AetherError,MaterialId,ObjectId};
use aether_geometry::{Mesh,AttributeValues,CustomAttribute,UvLayer,VertexGroup,ShapeKey};
use aether_math::{Mat4,Vec3};
use std::collections::{BTreeMap,BTreeSet};
use serde::{Deserialize,Serialize};
fn bad(s:impl Into<String>)->AetherError{AetherError::InvalidInput(s.into())}

/// Explicit built-in attribute storage information for join. Face.material_index
/// is always a u32 in legacy Mesh IR, so an all-zero field alone cannot tell
/// Blender's absent FACE layer from a present (possibly invalid) layer.
#[derive(Debug,Clone,Default,Serialize,Deserialize)]
#[serde(default,deny_unknown_fields)]
pub struct JoinOptions {
    /// Source objects for which the actual FACE material_index layer is present.
    /// A declaration applies to all selected users of the same mesh datablock.
    /// Nonzero Face indices also imply presence. Legacy default assumes an
    /// absent layer for all-zero indices unless explicitly marked here.
    pub material_index_present:BTreeSet<ObjectId>,
}

fn value_kind(values:&AttributeValues)->u8{
    match values{AttributeValues::Float(_)=>0,AttributeValues::Int(_)=>1,AttributeValues::Bool(_)=>2,AttributeValues::Vec3(_)=>3}
}
fn value_len(values:&AttributeValues)->usize{
    match values{AttributeValues::Float(v)=>v.len(),AttributeValues::Int(v)=>v.len(),AttributeValues::Bool(v)=>v.len(),AttributeValues::Vec3(v)=>v.len()}
}
fn empty(kind:u8)->AttributeValues{
    match kind{0=>AttributeValues::Float(vec![]),1=>AttributeValues::Int(vec![]),2=>AttributeValues::Bool(vec![]),_=>AttributeValues::Vec3(vec![])}
}
fn append(values:&mut AttributeValues,src:Option<&AttributeValues>,n:usize)->Result<(),AetherError>{
    match (values,src){
        (AttributeValues::Float(a),Some(AttributeValues::Float(b)))=>a.extend(b),
        (AttributeValues::Int(a),Some(AttributeValues::Int(b)))=>a.extend(b),
        (AttributeValues::Bool(a),Some(AttributeValues::Bool(b)))=>a.extend(b),
        (AttributeValues::Vec3(a),Some(AttributeValues::Vec3(b)))=>a.extend(b),
        (AttributeValues::Float(a),None)=>a.resize(a.len()+n,0.),
        (AttributeValues::Int(a),None)=>a.resize(a.len()+n,0),
        (AttributeValues::Bool(a),None)=>a.resize(a.len()+n,false),
        (AttributeValues::Vec3(a),None)=>a.resize(a.len()+n,[0.;3]),
        _=>return Err(bad("Attribute type conversion not implemented for join")),
    }Ok(())
}
fn domain_len(mesh:&Mesh,domain:&str)->Result<usize,AetherError>{
    match domain{
        "POINT"=>Ok(mesh.vertices.len()),"EDGE"=>Ok(mesh.edges.len()),"FACE"=>Ok(mesh.faces.len()),
        "CORNER"=>Ok(mesh.faces.iter().map(|f|f.vertices.len()).sum()),
        _=>Err(bad("Unsupported mesh attribute domain")),
    }
}
fn validate(mesh:&Mesh)->Result<(),AetherError>{
    let mut keys=BTreeSet::new();
    for key in &mesh.shape_keys{
        if !keys.insert(&key.name)||!key.value.is_finite()||key.offsets.len()!=mesh.vertices.len()||key.offsets.iter().flatten().any(|v|!v.is_finite()){
            return Err(bad("Invalid shape key base-relative offsets"))
        }
    }
    if mesh.vertices.iter().flatten().any(|v|!v.is_finite())||
        mesh.edges.iter().flatten().any(|&v|v as usize>=mesh.vertices.len())||
        mesh.faces.iter().any(|f|f.vertices.len()<3||f.vertices.iter().any(|&v|v as usize>=mesh.vertices.len())){
        return Err(bad("Invalid join mesh geometry"))
    }
    let mut names=BTreeSet::new();
    for a in &mesh.custom_attributes{
        if !names.insert(&a.name)||value_len(&a.values)!=domain_len(mesh,&a.domain)?{
            return Err(bad("Duplicate attribute or invalid domain length"))
        }
        let finite=match &a.values{
            AttributeValues::Float(v)=>v.iter().all(|x|x.is_finite()),
            AttributeValues::Vec3(v)=>v.iter().flatten().all(|x|x.is_finite()),
            _=>true,
        };
        if !finite{return Err(bad("Nonfinite attribute"))}
    }
    let mut uv_names=BTreeSet::new();
    for uv in &mesh.uv_layers{
        if !uv_names.insert(&uv.name)||uv.face_corner_uvs.len()!=mesh.faces.len()||
            uv.face_corner_uvs.iter().zip(&mesh.faces).any(|(v,f)|v.len()!=f.vertices.len()||v.iter().flatten().any(|x|!x.is_finite())){
            return Err(bad("Invalid UV layer layout"))
        }
    }
    for v in mesh.vertex_colors.values(){
        if v.len()!=mesh.vertices.len()||v.iter().flatten().any(|x|!x.is_finite()){return Err(bad("Unsupported vertex color domain or invalid values"))}
    }
    let mut group_names=BTreeSet::new();
    for g in &mesh.vertex_groups{
        let mut vi=BTreeSet::new();
        if !group_names.insert(&g.name)||g.weights.iter().any(|(i,w)|*i as usize>=mesh.vertices.len()||!vi.insert(*i)||!w.is_finite()||!(0.0..=1.0).contains(w)){
            return Err(bad("Invalid vertex group weights"))
        }
    }
    for r in &mesh.regions{
        if r.face_indices.iter().any(|&i|i as usize>=mesh.faces.len()){return Err(bad("Invalid named region"))}
    }
    Ok(())
}

#[derive(Clone,PartialEq,Eq)]
enum Slot { Id(MaterialId), Name(String) }
fn per_mesh_slots(o:&SceneObject,id_mode:bool,have_slots:bool)->Result<Vec<(Slot,String)>,AetherError>{
    if id_mode{
        if o.materials.is_empty(){
            if have_slots&&(!o.source_mesh.faces.is_empty()||!o.source_mesh.material_slots.is_empty()){
                return Err(bad("ID-backed join with missing/NULL material identity is not represented; use explicit material slots"))
            }
            return Ok(vec![])
        }
        if o.materials.iter().any(|m|m.0==0)||(!o.source_mesh.material_slots.is_empty()&&o.source_mesh.material_slots.len()!=o.materials.len()){
            return Err(bad("Invalid ID/name material slot mapping"))
        }
        return Ok(o.materials.iter().enumerate().map(|(i,&id)|(Slot::Id(id),o.source_mesh.material_slots.get(i).cloned().unwrap_or_default())).collect())
    }
    if o.source_mesh.material_slots.is_empty()&&have_slots&&!o.source_mesh.faces.is_empty(){
        // Blender creates a real null slot when joining material-bearing and
        // material-less meshes. Name-only IR represents this as empty string.
        return Ok(vec![(Slot::Name(String::new()),String::new())])
    }
    Ok(o.source_mesh.material_slots.iter().map(|name|(Slot::Name(name.clone()),name.clone())).collect())
}
fn merged_data(ops:&[(&SceneObject,Mat4)],options:&JoinOptions)->Result<(Mesh,Vec<MaterialId>),AetherError>{
    let mut vertices=Vec::new();let mut edges=Vec::new();let mut faces=Vec::new();
    let mut attrs:BTreeMap<String,CustomAttribute>=BTreeMap::new();
    let mut uv:BTreeMap<String,UvLayer>=BTreeMap::new();
    let mut color:BTreeMap<String,Vec<[f32;4]>>=BTreeMap::new();
    let mut groups:BTreeMap<String,VertexGroup>=BTreeMap::new();
    let mut regions=Vec::new();let mut region_ids=BTreeSet::new();
    let mut keys:Vec<ShapeKey>=Vec::new();
    let mut slots:Vec<(Slot,String)>=Vec::new();
    let id_mode=ops.iter().any(|(o,_)|!o.materials.is_empty());
    let have_slots=id_mode||ops.iter().any(|(o,_)|!o.source_mesh.material_slots.is_empty());
    for (o,_) in ops{
        let m=&o.source_mesh;validate(m)?;
        for a in &m.custom_attributes{
            if let Some(old)=attrs.get(&a.name){
                if old.domain!=a.domain||value_kind(&old.values)!=value_kind(&a.values){
                    return Err(bad(format!("Attribute '{}' domain/type conflict: explicit Blender promotion required",a.name)))
                }
            }else{
                attrs.insert(a.name.clone(),CustomAttribute{name:a.name.clone(),domain:a.domain.clone(),values:empty(value_kind(&a.values))});
            }
        }
        for u in &m.uv_layers{uv.entry(u.name.clone()).or_insert_with(||UvLayer{name:u.name.clone(),face_corner_uvs:vec![]});}
        for c in m.vertex_colors.keys(){color.entry(c.clone()).or_default();}
        for g in &m.vertex_groups{groups.entry(g.name.clone()).or_insert_with(||VertexGroup{name:g.name.clone(),weights:vec![]});}
        // Active key values/order win identical names, followed by new source keys.
        for k in &m.shape_keys{
            if !keys.iter().any(|old|old.name==k.name){keys.push(ShapeKey{name:k.name.clone(),value:k.value,offsets:vec![]});}
        }
    }
    let mut slot_maps=Vec::new();
    for (o,_) in ops{
        let operand_slots=per_mesh_slots(o,id_mode,have_slots)?;
        let mut slot_map=Vec::new();
        for (key,name) in operand_slots{
            let i=if let Some(i)=slots.iter().position(|(k,_)|*k==key){
                if !name.is_empty()&&!slots[i].1.is_empty()&&name!=slots[i].1{return Err(bad("Conflicting names for the same material identity"))}
                if slots[i].1.is_empty(){slots[i].1=name;}i
            }else{slots.push((key,name));slots.len()-1};
            slot_map.push(i as u32);
        }
        slot_maps.push(slot_map);
    }
    let presence_meshes:BTreeSet<_>=ops.iter().filter(|(o,_)|options.material_index_present.contains(&o.id)).map(|(o,_)|o.mesh_id).collect();
    for ((o,matrix),slot_map) in ops.iter().zip(&slot_maps){
        let m=&o.source_mesh;
        let vo=u32::try_from(vertices.len()).map_err(|_|bad("Join vertex index overflow"))?;
        let fo=u32::try_from(faces.len()).map_err(|_|bad("Join face index overflow"))?;
        if vertices.len().saturating_add(m.vertices.len())>u32::MAX as usize||faces.len().saturating_add(m.faces.len())>u32::MAX as usize{
            return Err(bad("Join index budget exceeded"))
        }
        let source_has_slots=if id_mode{!o.materials.is_empty()}else{!m.material_slots.is_empty()};
        let material_index_present=presence_meshes.contains(&o.mesh_id)||m.faces.iter().any(|f| f.material_index!=0);
        for &v in &m.vertices{
            let point=matrix.transform_point(Vec3::from_array(v)).to_array();
            if point.iter().any(|v|!v.is_finite()){return Err(bad("Invalid join transform"))}
            vertices.push(point);
        }
        edges.extend(m.edges.iter().map(|e|[e[0]+vo,e[1]+vo]));
        for f in &m.faces{
            let mut f=f.clone();
            for v in &mut f.vertices{*v+=vo;}
            f.material_index=if slots.len()<=1{
                // Blender doesn't construct a material_index layer if at most one
                // destination material exists.
                0
            }else if !source_has_slots&&material_index_present{
                // Even invalid explicitly stored values are intentionally retained
                // by BKE mesh_join.cc when source totcol==0.
                f.material_index
            }else if !material_index_present{
                *slot_map.first().ok_or_else(||bad("Missing first material mapping"))?
            }else{
                // BKE clamps source indices to source slot bounds before mapping.
                let last=slot_map.len().checked_sub(1).ok_or_else(||bad("Missing material slot map"))?;
                slot_map[(f.material_index as usize).min(last)]
            };
            faces.push(f);
        }
        for (name,out) in &mut attrs{
            let incoming=m.custom_attributes.iter().find(|a|&a.name==name).map(|a|&a.values);
            append(&mut out.values,incoming,domain_len(m,&out.domain)?)?;
        }
        for (name,out) in &mut uv{
            if let Some(layer)=m.uv_layers.iter().find(|l|&l.name==name){
                out.face_corner_uvs.extend(layer.face_corner_uvs.clone());
            }else{
                out.face_corner_uvs.extend(m.faces.iter().map(|f|vec![[0.;2];f.vertices.len()]));
            }
        }
        for (name,out) in &mut color{
            if let Some(v)=m.vertex_colors.get(name){out.extend(v)}else{out.resize(out.len()+m.vertices.len(),[0.;4]);}
        }
        for key in &mut keys{
            if let Some(incoming)=m.shape_keys.iter().find(|k|k.name==key.name){
                // Offsets are vectors in the base-relative Mesh IR. Translation is
                // excluded; the actual source-to-target linear matrix is applied.
                for &offset in &incoming.offsets{
                    let v=matrix.transform_vector(Vec3::from_array(offset)).to_array();
                    if v.iter().any(|x|!x.is_finite()){return Err(bad("Nonfinite transformed shape key offset"))}
                    key.offsets.push(v);
                }
            }else{key.offsets.resize(key.offsets.len()+m.vertices.len(),[0.;3]);}
        }
        for g in &m.vertex_groups{
            groups.get_mut(&g.name).unwrap().weights.extend(g.weights.iter().map(|&(i,w)|(i+vo,w)));
        }
        for r in &m.regions{
            let mut r=r.clone();
            if !region_ids.insert(r.id){return Err(bad("Named region identity collision in join"))}
            for f in &mut r.face_indices{*f+=fo;}
            regions.push(r);
        }
    }
    let mut out=Mesh::new(ops[0].0.source_mesh.name.clone(),vertices,faces);
    out.edges=edges; // Mesh::new only derives face edges, never discard loose edges.
    out.custom_attributes=attrs.into_values().collect();out.uv_layers=uv.into_values().collect();
    out.vertex_colors=color;out.vertex_groups=groups.into_values().collect();out.regions=regions;out.shape_keys=keys;
    if !id_mode&&ops[0].0.source_mesh.material_slots.is_empty()&&slots.len()==1&&slots[0].0==Slot::Name(String::new()){
        // BKE: no new singleton NULL slot if active object originally had none.
        slots.clear();
    }
    let ids=slots.iter().filter_map(|(k,_)|if let Slot::Id(id)=k{Some(*id)}else{None}).collect();
    // Name-only keeps actual null slots, ID mode may have no names at all.
    out.material_slots=if id_mode&&slots.iter().all(|(_,name)|name.is_empty()){vec![]}else{slots.into_iter().map(|(_,n)|n).collect()};
    Ok((out,ids))
}

/// Decompose a shear-free affine TRS into Blender XYZ Euler representation.
/// Scene's legacy Object transform cannot persist a general sheared matrix.
pub(crate) fn exact_trs(m:Mat4)->Result<aether_math::Transform,AetherError>{
    use aether_math::Transform;
    if m.m.iter().flatten().any(|v|!v.is_finite())||m.m[3]!=[0.,0.,0.,1.]{return Err(bad("Invalid affine transform"))}
    let mut scale:[f64;3]=std::array::from_fn(|j|(0..3).map(|i|m.m[i][j]*m.m[i][j]).sum::<f64>().sqrt());
    if scale.iter().any(|v|!v.is_finite()||*v<1e-12){return Err(bad("Child keep-world transform is singular"))}
    let mut r:[[f64;3];3]=std::array::from_fn(|i|std::array::from_fn(|j|m.m[i][j]/scale[j]));
    for i in 0..3{for j in i+1..3{
        let d=(0..3).map(|k|r[k][i]*r[k][j]).sum::<f64>();
        if d.abs()>1e-9{return Err(bad("Child keep-world transform has shear; persistent parent-inverse context required"))}
    }}
    let det=r[0][0]*(r[1][1]*r[2][2]-r[1][2]*r[2][1])-r[0][1]*(r[1][0]*r[2][2]-r[1][2]*r[2][0])+r[0][2]*(r[1][0]*r[2][1]-r[1][1]*r[2][0]);
    if det<0.{scale[0]=-scale[0];for row in &mut r{row[0]=-row[0];}}
    let y=(-r[2][0]).clamp(-1.,1.).asin();
    let (x,z)=if y.cos().abs()>1e-8{(r[2][1].atan2(r[2][2]),r[1][0].atan2(r[0][0]))}else{((-r[1][2]).atan2(r[1][1]),0.)};
    let t=Transform{location:[m.m[0][3],m.m[1][3],m.m[2][3]],rotation_euler:[x,y,z],scale};
    if t.to_matrix().m.iter().flatten().zip(m.m.iter().flatten()).any(|(a,b)|(a-b).abs()>1e-8*b.abs().max(1.)){
        return Err(bad("Child keep-world affine transform not representable as exact TRS"))
    }
    Ok(t)
}

impl Scene{
    pub fn join_source_meshes(&mut self,target_name:&str,other_names:&[String])->Result<(),AetherError>{
        self.join_source_meshes_with_options(target_name,other_names,&JoinOptions::default())
    }
    pub fn join_source_meshes_with_options(&mut self,target_name:&str,other_names:&[String],options:&JoinOptions)->Result<(),AetherError>{
        let unique=|name:&str|->Result<ObjectId,AetherError>{
            let mut matches=self.objects.values().filter(|o|o.name==name);
            let id=matches.next().ok_or_else(||bad(format!("Missing join object '{name}'")))?.id;
            if matches.next().is_some(){return Err(bad("Ambiguous join object name"))}Ok(id)
        };
        let target=unique(target_name)?;
        let mut selected=BTreeSet::new();
        for name in other_names{let id=unique(name)?;if id!=target{selected.insert(id);}}
        if options.material_index_present.iter().any(|id|*id!=target&&!selected.contains(id)){
            return Err(bad("Material index presence supplied for object outside join selection"))
        }
        if selected.is_empty(){return Ok(())}
        if !self.object_constraints.is_empty(){
            self.validate_object_constraints()?;
            for id in std::iter::once(&target).chain(selected.iter()){
                if self.has_effective_object_constraints_in_ancestry(*id)?{return Err(bad("Constrained join operand requires evaluated geometry context"))}
            }
        }
        // Surviving children of deleted join operands would dangle. Their keep-world
        // unparenting requires persistent parent-inverse handling, not guessed motion.
        if self.objects.values().any(|o|!selected.contains(&o.id)&&o.parent.is_some_and(|id|selected.contains(&id))){
            return Err(bad("Join would leave a surviving child of a removed object; explicitly resolve parenting"))
        }
        let active=&self.objects[&target];
        if active.object_type!="MESH"||selected.iter().any(|id|self.objects[id].object_type!="MESH"){return Err(bad("Join supports mesh objects only"))}
        let active_mesh_id=active.mesh_id;
        let active_bytes=serde_json::to_vec(&active.source_mesh).map_err(|e|bad(e.to_string()))?;
        for user in self.objects.values().filter(|o|o.mesh_id==active_mesh_id){
            if serde_json::to_vec(&user.source_mesh).map_err(|e|bad(e.to_string()))?!=active_bytes||user.materials!=active.materials{
                return Err(bad("Shared active datablock has conflicting mesh or object-level material overrides"))
            }
        }
        for &oid in &selected {
            let object=&self.objects[&oid];
            let source=serde_json::to_vec(&object.source_mesh).map_err(|e|bad(e.to_string()))?;
            for user in self.objects.values().filter(|o|o.mesh_id==object.mesh_id){
                if serde_json::to_vec(&user.source_mesh).map_err(|e|bad(e.to_string()))?!=source{
                    return Err(bad("Shared source datablock has conflicting mesh data"))
                }
            }
        }
        let inv=self.object_world_matrix(target)?.inverse_affine().ok_or_else(||bad("Singular active world matrix"))?;
        let mut ops=vec![(active,Mat4::IDENTITY)];
        for &id in &selected{ops.push((&self.objects[&id],inv.mul_mat(self.object_world_matrix(id)?)));}
        // Complete and validate before any scene mutation.
        let (joined,materials)=merged_data(&ops,options)?;
        let mut stage=self.clone();
        for id in &selected{
            let old=stage.objects.remove(id).unwrap();
            stage.edit_selections.remove(id);stage.semantics.roles.remove(id);
            stage.semantics.relations.retain(|r|r.from!=*id&&r.to!=*id);
            stage.memory.geometry_refs.remove(&old.name);
        }
        stage.unlink_deleted_object_constraints(&selected);
        stage.validate_object_constraints()?;
        let revision=stage.revision.0+1;
        for o in stage.objects.values_mut().filter(|o|o.mesh_id==active_mesh_id){
            o.source_mesh=joined.clone();o.materials=materials.clone();
            if let Some(sel)=stage.edit_selections.get_mut(&o.id){sel.prune_to_mesh(&joined);}
            stage.memory.geometry_refs.insert(o.name.clone(),format!("aether://mesh/{}/revision/{revision}",active_mesh_id.0));
        }
        stage.semantics.clear_inferred();
        stage.bump_revision(format!("join raw mesh sources into '{target_name}'"));
        *self=stage;
        Ok(())
    }
}
