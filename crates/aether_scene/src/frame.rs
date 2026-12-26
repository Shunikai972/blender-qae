//! Explicit frame evaluation for object-space parenting, shared mesh datablocks,
//! linear transform tracks, world-space Copy Location and nested collection instances.
//! Never mutates the editable Scene. A successful frame publishes immutable COW data.
use crate::{Scene,lattice::Lattice,object_constraints::ObjectConstraintKind};
use aether_core::{AetherError,MeshId,ObjectId};
use aether_depsgraph::evaluation::EvaluationGraph;
use aether_geometry::{Mesh,Bvh};
use aether_math::{Mat4,Transform,Vec3};
use serde::{Deserialize,Serialize};
use std::collections::{BTreeMap,BTreeSet};
use std::sync::Arc;
fn bad(s:impl Into<String>)->AetherError { AetherError::InvalidInput(s.into()) }

#[derive(Debug,Clone,Copy,PartialEq,Eq,PartialOrd,Ord)]
pub enum FrameKey { Source(MeshId), Local(ObjectId), Matrix(ObjectId), World(ObjectId) }
#[derive(Debug)]
enum Value { Mesh(Arc<Mesh>), Matrix(Mat4) }

#[derive(Debug,Clone,Copy,Serialize,Deserialize)]
pub struct TransformKey { pub frame:f64,pub transform:Transform }

#[derive(Debug,Clone,Copy,Serialize,Deserialize)]
pub struct CopyLocation {
    pub target:ObjectId, pub axes:[bool;3], pub invert:[bool;3],
    pub use_offset:bool, pub influence:f64,
}

/// Members are explicit object IDs in the source collection. The instance offset
/// is subtracted before applying the instancer's world transform.
#[derive(Debug,Clone,Serialize,Deserialize)]
pub struct CollectionInstance {
    pub members:Vec<ObjectId>,
    pub offset:[f64;3],
}

#[derive(Debug,Clone,Default,Serialize,Deserialize)]
#[serde(default,deny_unknown_fields)]
pub struct FrameOptions {
    pub parent_inverse:BTreeMap<ObjectId,Mat4>,
    pub tracks:BTreeMap<ObjectId,Vec<TransformKey>>,
    pub copy_location:BTreeMap<ObjectId,Vec<CopyLocation>>,
    pub collections:BTreeMap<ObjectId,CollectionInstance>,
    pub root_instancers:Vec<ObjectId>,
}

/// Explicit cross-object lattice modifier context; separate from FrameOptions to
/// preserve existing serialized graphs and public literals.
#[derive(Debug,Clone,Default,Serialize,Deserialize)]
#[serde(default,deny_unknown_fields)]
pub struct FrameDeformOptions {
    pub lattices:BTreeMap<ObjectId,Lattice>,
    pub bindings:BTreeMap<ObjectId,Vec<LatticeBinding>>,
}
#[derive(Debug,Clone,Serialize,Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LatticeBinding {
    pub lattice:ObjectId,
    /// Position relative to the existing modifier entries (including disabled
    /// entries). 0 applies before all, len applies after all. Equal positions
    /// execute in list order.
    pub insert_before_modifier:usize,
    pub strength:f64,
    pub vertex_group:Option<String>,
    pub invert_vertex_group:bool,
}

/// Additive AI-first demand: every object's transform is evaluated, but only
/// explicitly requested geometry is copied/modified/transformed or indexed.
#[derive(Debug,Clone,Default,Serialize,Deserialize)]
#[serde(default,deny_unknown_fields)]
pub struct FrameDemand {
    pub local_meshes:BTreeSet<ObjectId>,
    pub world_meshes:BTreeSet<ObjectId>,
    pub spatial_indexes:BTreeSet<ObjectId>,
    pub include_instances:bool,
}
impl FrameDemand {
    pub fn all(scene:&Scene)->Self{
        Self{local_meshes:BTreeSet::new(),world_meshes:scene.objects.keys().copied().collect(),
            spatial_indexes:BTreeSet::new(),include_instances:true}
    }
}

#[derive(Debug,Clone)]
pub struct EvaluatedInstance {
    pub path:Vec<ObjectId>,
    pub object:ObjectId,
    pub matrix:Mat4,
}

#[derive(Default)]
pub struct FrameRuntime {
    graph:EvaluationGraph<FrameKey,Value>,
    signatures:BTreeMap<FrameKey,Vec<u8>>,
    instances:Vec<EvaluatedInstance>,
    spatial:BTreeMap<ObjectId,(Arc<Mesh>,Arc<Bvh>)>,
    frame:Option<f64>,
}

fn finite_mat(m:&Mat4)->bool {m.m.iter().flatten().all(|v|v.is_finite())}
fn finite_transform(t:&Transform)->bool {
    t.location.iter().chain(&t.rotation_euler).chain(&t.scale).all(|v|v.is_finite())
}
fn encode(v:&impl Serialize)->Result<Vec<u8>,AetherError> {
    serde_json::to_vec(v).map_err(|e|bad(e.to_string()))
}

fn sample_track(keys:&[TransformKey],t:f64)->Result<Option<Transform>,AetherError> {
    if keys.iter().any(|k|!k.frame.is_finite()||!finite_transform(&k.transform))
        || keys.windows(2).any(|k|k[0].frame>=k[1].frame) {
        return Err(bad("Transform keys must be finite and strictly increasing"));
    }
    let Some(first)=keys.first() else { return Ok(None) };
    let last=keys.last().unwrap();
    if t<=first.frame {return Ok(Some(first.transform))}
    if t>=last.frame {return Ok(Some(last.transform))}
    let upper=keys.partition_point(|k| k.frame<t);
    let (a,b)=(&keys[upper-1],&keys[upper]);
    let u=(t-a.frame)/(b.frame-a.frame);
    let lerp=|x:[f64;3],y:[f64;3]|std::array::from_fn(|i|x[i]+(y[i]-x[i])*u);
    Ok(Some(Transform{
        location:lerp(a.transform.location,b.transform.location),
        rotation_euler:lerp(a.transform.rotation_euler,b.transform.rotation_euler),
        scale:lerp(a.transform.scale,b.transform.scale),
    }))
}
impl FrameRuntime {
    pub fn frame(&self)->Option<f64>{self.frame}
    pub fn version(&self,k:FrameKey)->Option<u64>{self.graph.version(&k)}
    pub fn local_mesh(&self,id:ObjectId)->Option<&Arc<Mesh>> {mesh(self.graph.get(&FrameKey::Local(id))?)}
    pub fn source_mesh(&self,id:MeshId)->Option<&Arc<Mesh>> {mesh(self.graph.get(&FrameKey::Source(id))?)}
    pub fn world_mesh(&self,id:ObjectId)->Option<&Arc<Mesh>> {mesh(self.graph.get(&FrameKey::World(id))?)}
    pub fn matrix(&self,id:ObjectId)->Option<Mat4> {matrix(self.graph.get(&FrameKey::Matrix(id))?)}
    pub fn instances(&self)->&[EvaluatedInstance] {&self.instances}
    /// BVH built only for a demanded world mesh and shared while the mesh snapshot is clean.
    pub fn spatial_index(&self,id:ObjectId)->Option<&Arc<Bvh>>{self.spatial.get(&id).map(|(_,b)|b)}

    /// Reconcile public editable scene inputs, including direct field mutations that
    /// did not bump revision. COW clean branches keep pointer identity. A failed
    /// topology, evaluation or instance expansion publishes nothing.
    pub fn evaluate(&mut self, scene:&Scene, options:&FrameOptions,workers:usize)->Result<Vec<FrameKey>,AetherError> {
        self.evaluate_demand(scene,options,&FrameDemand::all(scene),workers)
    }

    pub fn evaluate_demand(&mut self,scene:&Scene,options:&FrameOptions,demand:&FrameDemand,workers:usize)->Result<Vec<FrameKey>,AetherError>{
        self.evaluate_with_deformations(scene,options,&FrameDeformOptions::default(),demand,workers)
    }

    pub fn evaluate_with_deformations(&mut self,scene:&Scene,options:&FrameOptions,deforms:&FrameDeformOptions,
                                     demand:&FrameDemand,workers:usize)->Result<Vec<FrameKey>,AetherError>{
        if !scene.frame.is_finite() {return Err(bad("Non-finite scene frame"))}
        scene.validate_object_constraint_records()?;
        for &id in deforms.lattices.keys(){
            if scene.objects.get(&id).is_none_or(|o|o.object_type!="LATTICE"){
                return Err(bad("Lattice context requires an actual lattice owner object"))
            }
        }
        for (&id,bindings) in &deforms.bindings{
            let obj=scene.objects.get(&id).ok_or_else(||bad("Missing lattice modifier object"))?;
            if obj.object_type!="MESH"||bindings.len()>256||
                bindings.windows(2).any(|p|p[0].insert_before_modifier>p[1].insert_before_modifier)||
                bindings.iter().any(|b|!deforms.lattices.contains_key(&b.lattice)||b.insert_before_modifier>obj.modifiers.len()||!b.strength.is_finite()) {
                return Err(bad("Invalid lattice modifier binding/order"))
            }
        }

        let world:BTreeSet<_>=demand.world_meshes.union(&demand.spatial_indexes).copied().collect();
        let locals:BTreeSet<_>=world.union(&demand.local_meshes).copied().collect();
        if locals.iter().any(|id|!scene.objects.contains_key(id)){return Err(bad("Demand includes nonexistent object"))}
        let source_ids:BTreeSet<_>=locals.iter().map(|id|scene.objects[id].mesh_id).collect();
        for id in options.parent_inverse.keys().chain(options.tracks.keys()).chain(options.copy_location.keys())
            .chain(options.collections.keys()).chain(options.root_instancers.iter()) {
            if !scene.objects.contains_key(id) {return Err(bad(format!("Missing option object {}",id.0)))}
        }
        let mut topology:BTreeMap<FrameKey,BTreeSet<FrameKey>>=BTreeMap::new();
        let mut signatures=BTreeMap::new();
        let mut sources=BTreeMap::new();
        let mut transforms=BTreeMap::new();
        for (&id,obj) in &scene.objects {
            if id!=obj.id || !finite_transform(&obj.transform) {
                return Err(bad("Invalid source object"));
            }
            // Validate every editable user of demanded source data, even if its own
            // object geometry was not requested. No false cache hit on divergent copies.
            if source_ids.contains(&obj.mesh_id){
                if obj.source_mesh.vertices.iter().flatten().any(|v|!v.is_finite()) ||
                    obj.source_mesh.faces.iter().flat_map(|f|&f.vertices).any(|&v|v as usize>=obj.source_mesh.vertices.len()) ||
                    obj.source_mesh.edges.iter().flatten().any(|&v|v as usize>=obj.source_mesh.vertices.len()){
                    return Err(bad("Invalid demanded source geometry"))
                }
                let source_key=FrameKey::Source(obj.mesh_id);
                let sig=encode(&obj.source_mesh)?;
                if let Some(old)=signatures.insert(source_key,sig.clone()){
                    if old!=sig{return Err(bad("Shared mesh ID has conflicting editable data"))}
                }
                sources.insert(obj.mesh_id,&obj.source_mesh);
                topology.insert(source_key,BTreeSet::new());
                if locals.contains(&id){
                    let bindings=deforms.bindings.get(&id).map(Vec::as_slice).unwrap_or_default();
                    let mut deps=BTreeSet::from([source_key]);
                    if !bindings.is_empty(){
                        deps.insert(FrameKey::Matrix(id));
                        for b in bindings{deps.insert(FrameKey::Matrix(b.lattice));}
                    }
                    topology.insert(FrameKey::Local(id),deps);
                    let context:Vec<_>=bindings.iter().map(|b|(b,&deforms.lattices[&b.lattice])).collect();
                    signatures.insert(FrameKey::Local(id),encode(&(&obj.modifiers,context))?);
                }
            }
            let t=sample_track(options.tracks.get(&id).map(Vec::as_slice).unwrap_or_default(),scene.frame)?.unwrap_or(obj.transform);
            if !finite_transform(&t) {return Err(bad("Non-finite sampled transform"))}
            transforms.insert(id,t.to_matrix());
            let pinv=options.parent_inverse.get(&id).copied().unwrap_or(Mat4::IDENTITY);
            if !finite_mat(&pinv)||pinv.m[3]!=[0.,0.,0.,1.] {return Err(bad("Invalid parent inverse matrix"))}
            let constraints=options.copy_location.get(&id).map(Vec::as_slice).unwrap_or_default();
            if constraints.iter().any(|c|!c.influence.is_finite() || !(0.0..=1.0).contains(&c.influence)) {
                return Err(bad("Invalid Copy Location influence"))
            }
            let canonical=scene.object_constraints.get(&id).map(Vec::as_slice).unwrap_or_default();
            if !canonical.is_empty()&&!constraints.is_empty(){return Err(bad("Conflicting canonical and legacy Copy Location stack on same object"))}
            let mut ds=BTreeSet::new();
            if let Some(parent)=obj.parent {ds.insert(FrameKey::Matrix(parent));}
            ds.extend(constraints.iter().map(|c|FrameKey::Matrix(c.target)));
            ds.extend(canonical.iter().filter(|c|c.is_effective()).filter_map(|c|c.target().map(FrameKey::Matrix)));
            topology.insert(FrameKey::Matrix(id),ds);
            signatures.insert(FrameKey::Matrix(id),encode(&(t,pinv,obj.parent,constraints,canonical))?);
            if world.contains(&id){topology.insert(FrameKey::World(id), BTreeSet::from([FrameKey::Matrix(id),FrameKey::Local(id)]));}
        }
        let mut stage=self.graph.clone();
        stage.replace_topology(topology)?;
        for (k,v) in &signatures {
            if self.signatures.get(k)!=Some(v) {stage.invalidate(k);}
        }
        let done=stage.evaluate(workers,|key,deps|{
            let get_mesh=|k|deps.get(&k).and_then(|v|mesh(v)).ok_or_else(||bad("Expected mesh dependency"));
            let get_matrix=|k|deps.get(&k).and_then(|v|matrix(v)).ok_or_else(||bad("Expected transform dependency"));
            Ok(match *key {
                FrameKey::Source(id)=>Value::Mesh(Arc::new(sources[&id].clone())),
                FrameKey::Local(id)=>{
                    let obj=&scene.objects[&id];
                    let mut current=get_mesh(FrameKey::Source(obj.mesh_id))?.clone();
                    let bindings=deforms.bindings.get(&id).map(Vec::as_slice).unwrap_or_default();
                    if !bindings.is_empty()&&current.shape_keys.iter().any(|k|k.value!=0.0){
                        return Err(bad("Active shape-key evaluation before lattice requires explicit animation context"))
                    }
                    let mut cursor=0;
                    for i in 0..=obj.modifiers.len(){
                        while let Some(b)=bindings.get(cursor).filter(|b|b.insert_before_modifier==i){
                            let group=match b.vertex_group.as_ref().filter(|s|!s.is_empty()){
                                Some(name)=>{
                                    let mut groups=current.vertex_groups.iter().filter(|g|g.name==*name);
                                    if let Some(g)=groups.next(){
                                        if groups.next().is_some(){return Err(bad("Ambiguous lattice modifier group"))}
                                        let mut weights=vec![0.;current.vertices.len()];
                                        let mut seen=BTreeSet::new();
                                        for &(v,w) in &g.weights{
                                            if !seen.insert(v){return Err(bad("Duplicate lattice group vertex weight"))}
                                            let value=weights.get_mut(v as usize).ok_or_else(||bad("Lattice group vertex index stale"))?;
                                            *value=w as f64;
                                        }
                                        Some(weights)
                                    }else{
                                        // Real BKE lattice modifier: nonexistent named group is
                                        // unrestricted, including with invert enabled; existing
                                        // sparse group has zero for unassigned vertices.
                                        None
                                    }
                                }
                                None=>None,
                            };
                            let owner=get_matrix(FrameKey::Matrix(b.lattice))?;
                            let target=get_matrix(FrameKey::Matrix(id))?;
                            let evaluated=deforms.lattices[&b.lattice].deform(&current.vertices,target,owner,b.strength,group.as_deref(),b.invert_vertex_group)?;
                            let mut next=(*current).clone();
                            next.vertices=evaluated;next.recompute_normals();next.analytical_source=None;
                            current=Arc::new(next);cursor+=1;
                        }
                        if let Some(entry)=obj.modifiers.get(i).filter(|m|m.enabled){
                            current=Arc::new(entry.spec.evaluate(&current).0);
                        }
                    }
                    if current.vertices.iter().flatten().any(|v|!v.is_finite())||
                        current.faces.iter().flat_map(|f|&f.vertices).any(|&v|v as usize>=current.vertices.len())||
                        current.edges.iter().flatten().any(|&v|v as usize>=current.vertices.len()){
                        return Err(bad("Invalid evaluated local geometry"))
                    }
                    Value::Mesh(current)
                }
                FrameKey::Matrix(id)=>{
                    let mut m=transforms[&id];
                    if let Some(p)=scene.objects[&id].parent {
                        let pinv=options.parent_inverse.get(&id).copied().unwrap_or(Mat4::IDENTITY);
                        m=get_matrix(FrameKey::Matrix(p))?.mul_mat(pinv).mul_mat(m);
                    }
                    for c in options.copy_location.get(&id).into_iter().flatten() {
                        let target=get_matrix(FrameKey::Matrix(c.target))?;
                        copy_location_matrix(&mut m,target,c.axes,c.invert,c.use_offset,c.influence);
                    }
                    for c in scene.object_constraints.get(&id).into_iter().flatten().filter(|c|c.is_effective()){
                        match &c.kind{
                            ObjectConstraintKind::CopyLocation(settings)=>{
                                let target=get_matrix(FrameKey::Matrix(settings.target.ok_or_else(||bad("Inactive constraint target"))?))?;
                                copy_location_matrix(&mut m,target,settings.axes,settings.invert,settings.use_offset,c.influence);
                            }
                        }
                    }
                    if !finite_mat(&m){return Err(bad("Nonfinite evaluated matrix"))}
                    Value::Matrix(m)
                }
                FrameKey::World(id)=>{
                    let m=get_matrix(FrameKey::Matrix(id))?;
                    let out=get_mesh(FrameKey::Local(id))?.transformed(m);
                    if out.vertices.iter().flatten().any(|v|!v.is_finite()){return Err(bad("Nonfinite evaluated mesh"))}
                    Value::Mesh(Arc::new(out))
                }
            })
        })?;
        let mut instances=Vec::new();
        let mut roots=BTreeSet::new();
        for &root in options.root_instancers.iter().filter(|_|demand.include_instances) {
            if !roots.insert(root) {return Err(bad("Duplicate root instancer"))}
            let m=stage.get(&FrameKey::Matrix(root)).and_then(|v|matrix(v)).ok_or_else(||bad("Undefined instancer transform"))?;
            expand(root,m,&stage,options,&mut vec![root],&mut instances)?;
        }
        let mut spatial=BTreeMap::new();
        for &id in &demand.spatial_indexes {
            let m=stage.get(&FrameKey::World(id)).and_then(|v|mesh(v)).ok_or_else(||bad("Missing demanded world mesh"))?.clone();
            let index=match self.spatial.get(&id) {
                Some((old,b)) if Arc::ptr_eq(&m,old)=>b.clone(),
                _=>Arc::new(std::panic::catch_unwind(std::panic::AssertUnwindSafe(||Bvh::from_mesh(&m))).map_err(|_|bad("Spatial index build panicked"))?),
            };
            spatial.insert(id,(m,index));
        }
        self.graph=stage;
        self.spatial=spatial;
        self.signatures=signatures;
        self.instances=instances;
        self.frame=Some(scene.frame);
        Ok(done)
    }
}

fn copy_location_matrix(m:&mut Mat4,target:Mat4,axes:[bool;3],invert:[bool;3],use_offset:bool,influence:f64){
    for i in 0..3{if axes[i]{
        let v=target.m[i][3]*if invert[i]{-1.0}else{1.0};
        let old=m.m[i][3];let wanted=v+if use_offset{old}else{0.0};
        m.m[i][3]=old+(wanted-old)*influence;
    }}
}
fn mesh(v:&Value)->Option<&Arc<Mesh>> {if let Value::Mesh(m)=v {Some(m)} else {None}}
fn matrix(v:&Value)->Option<Mat4> {if let Value::Matrix(m)=v {Some(*m)} else {None}}
fn expand(
    owner:ObjectId,world:Mat4,stage:&EvaluationGraph<FrameKey,Value>,options:&FrameOptions,
    path:&mut Vec<ObjectId>,out:&mut Vec<EvaluatedInstance>
)->Result<(),AetherError>{
    if path.len()>64 {return Err(bad("Instance nesting exceeds 64"))}
    let collection=options.collections.get(&owner).ok_or_else(||bad("Missing explicit collection instance"))?;
    if collection.offset.iter().any(|v|!v.is_finite()){return Err(bad("Non-finite collection offset"))}
    let base=world.mul_mat(Mat4::from_translation(-Vec3::from_array(collection.offset)));
    let mut seen=BTreeSet::new();
    for &member in &collection.members {
        if !seen.insert(member) || path.contains(&member) {return Err(bad("Duplicate or recursive instance member"))}
        let m=base.mul_mat(stage.get(&FrameKey::Matrix(member)).and_then(|v|matrix(v)).ok_or_else(||bad("Missing instance member"))?);
        if !finite_mat(&m)||out.len()>=100_000{return Err(bad("Invalid or excessive instance output"))}
        path.push(member);
        out.push(EvaluatedInstance{path:path.clone(),object:member,matrix:m});
        if options.collections.contains_key(&member) {expand(member,m,stage,options,path,out)?;}
        path.pop();
    }
    Ok(())
}
