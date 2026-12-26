#![forbid(unsafe_code)]
//! Scene graph, revisions, modifier stack evaluation (source vs evaluated),
//! atomic transactions (begin/preview/commit/rollback/diff), lossless `.aether.json`
//! persistence, and constraint-driven clearance correction.

pub mod asset_catalog;
pub mod frame;
pub mod datablocks;
pub mod lattice;
pub mod metaball;
pub mod media_data;
pub mod persistence;
pub mod frame_document;
pub mod object_constraints;
pub mod join;
use aether_core::{
    AetherError, CorrespondenceStatus, ElementMappingRecord, IdAllocator, MaterialId, MeshId,
    ModifierId, ObjectId, OperationId, ProjectMemory, RevisionId, SceneId,
};
use aether_bmesh::{BMesh, QuadSplitMethod};
use aether_geometry::{Bvh, Mesh, MeshSelection};
use aether_math::{Transform, Vec3};
pub use aether_modifiers::{apply_bevel, ModifierSpec, SimpleDeformMode};
use aether_semantics::SemanticGraph;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ModifierEntry {
    pub id: ModifierId,
    pub name: String,
    pub enabled: bool,
    pub spec: ModifierSpec,
}

fn default_object_type() -> String {
    "MESH".to_string()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneObject {
    pub id: ObjectId,
    pub mesh_id: MeshId,
    pub name: String,
    #[serde(default = "default_object_type")]
    pub object_type: String,
    pub parent: Option<ObjectId>,
    pub collection: String,
    pub transform: Transform,
    pub source_mesh: Mesh,
    pub modifiers: Vec<ModifierEntry>,
    pub semantic_role: Option<String>,
    pub materials: Vec<MaterialId>,
}

impl SceneObject {
    /// Evaluate local-space modifier stack (source -> procedural/evaluated).
    pub fn evaluate_local_mesh(&self) -> (Mesh, Vec<String>) {
        let mut current = self.source_mesh.clone();
        let mut notes = Vec::new();
        for m in &self.modifiers {
            if !m.enabled {
                continue;
            }
            let (next, note) = m.spec.evaluate(&current);
            current = next;
            notes.push(format!("{}: {note}", m.name));
        }
        (current, notes)
    }

    /// Evaluated world-space mesh (source -> modifiers -> object world transform).
    pub fn evaluate_world_mesh(&self) -> (Mesh, Vec<String>) {
        let (local, notes) = self.evaluate_local_mesh();
        (world_from_owned(local, self.transform.to_matrix()), notes)
    }
}

/// A modifier stack has already produced an owned local mesh. Reuse its
/// storage when applying the world matrix; normals must reflect transformed faces.
pub(crate) fn world_from_owned(mut mesh: Mesh, matrix: aether_math::Mat4) -> Mesh {
    for vertex in &mut mesh.vertices {
        *vertex=matrix.transform_point(Vec3::from_array(*vertex)).to_array();
    }
    mesh.recompute_normals();
    mesh
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneDiffEntry {
    pub object_name: String,
    pub change: String, // "added", "removed", "modified"
    pub details: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SceneDiff {
    pub from_revision: RevisionId,
    pub to_revision: RevisionId,
    pub entries: Vec<SceneDiffEntry>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Scene {
    pub schema_version: String,
    pub id: SceneId,
    pub name: String,
    pub revision: RevisionId,
    pub frame: f64,
    pub fps: f64,
    pub allocator: IdAllocator,
    pub objects: BTreeMap<ObjectId, SceneObject>,
    #[serde(default)]
    pub edit_selections: BTreeMap<ObjectId, MeshSelection>,
    /// Canonical authored object constraints. Legacy JSON without the field
    /// remains empty; empty maps do not change the serialized field set.
    #[serde(default,skip_serializing_if="BTreeMap::is_empty")]
    pub object_constraints:BTreeMap<ObjectId,Vec<object_constraints::ObjectConstraintRecord>>,
    pub semantics: SemanticGraph,
    pub memory: ProjectMemory,
}

impl Scene {
    pub fn new(name: impl Into<String>) -> Self {
        let mut allocator = IdAllocator::default();
        let id = SceneId(allocator.next_raw());
        Self {
            schema_version: "aether.scene/0.1".to_string(),
            id,
            name: name.into(),
            revision: RevisionId(0),
            frame: 1.0,
            fps: 24.0,
            allocator,
            objects: BTreeMap::new(),
            edit_selections: BTreeMap::new(),
            object_constraints:BTreeMap::new(),
            semantics: SemanticGraph::default(),
            memory: ProjectMemory::default(),
        }
    }

    pub fn selection(&self, object_name: &str) -> Result<MeshSelection, AetherError> {
        let obj = self
            .find_by_name(object_name)
            .ok_or_else(|| AetherError::NotFound(format!("Object '{object_name}'")))?;
        let mut sel = self
            .edit_selections
            .get(&obj.id)
            .cloned()
            .unwrap_or_default();
        sel.prune_to_mesh(&obj.source_mesh);
        Ok(sel)
    }

    pub fn set_selection(
        &mut self,
        object_name: &str,
        mut sel: MeshSelection,
    ) -> Result<(), AetherError> {
        let obj = self
            .find_by_name(object_name)
            .ok_or_else(|| AetherError::NotFound(format!("Object '{object_name}'")))?;
        let id = obj.id;
        sel.prune_to_mesh(&obj.source_mesh);
        self.edit_selections.insert(id, sel);
        Ok(())
    }

    pub fn bump_revision(&mut self, note: impl Into<String>) -> RevisionId {
        self.revision = RevisionId(self.revision.0 + 1);
        self.memory.record_modification(format!("rev:{}: {}", self.revision.0, note.into()));
        self.revision
    }

    pub fn add_object(
        &mut self,
        name: impl Into<String>,
        mesh: Mesh,
        transform: Transform,
    ) -> ObjectId {
        let id = ObjectId(self.allocator.next_raw());
        let mesh_id = MeshId(self.allocator.next_raw());
        let n = name.into();
        let obj = SceneObject {
            id,
            mesh_id,
            name: n.clone(),
            object_type: default_object_type(),
            parent: None,
            collection: "Collection".to_string(),
            transform,
            source_mesh: mesh,
            modifiers: Vec::new(),
            semantic_role: None,
            materials: Vec::new(),
        };
        self.objects.insert(id, obj);
        self.memory.geometry_refs.insert(
            n.clone(),
            format!("aether://mesh/{}/revision/{}", mesh_id.0, self.revision.0 + 1),
        );
        self.bump_revision(format!("add_object '{n}'"));
        id
    }

    pub fn find_by_name(&self, name: &str) -> Option<&SceneObject> {
        self.objects.values().find(|o| o.name == name)
    }

    pub fn find_by_name_mut(&mut self, name: &str) -> Option<&mut SceneObject> {
        self.objects.values_mut().find(|o| o.name == name)
    }

    pub fn add_modifier(&mut self, object_name: &str, name: impl Into<String>, spec: ModifierSpec) -> Result<ModifierId, AetherError> {
        if self.find_by_name(object_name).is_none() {
            return Err(AetherError::NotFound(format!("Object '{object_name}'")));
        }
        let mod_id = ModifierId(self.allocator.next_raw());
        let op_id = OperationId(self.allocator.next_raw());
        let src_rev = self.revision;
        let mod_type = spec.blender_type_name();
        let mname = name.into();
        let obj = self
            .find_by_name_mut(object_name)
            .ok_or_else(|| AetherError::NotFound(format!("Object '{object_name}'")))?;
        let orig_v = obj.source_mesh.vertices.len();
        obj.modifiers.push(ModifierEntry {
            id: mod_id,
            name: mname.clone(),
            enabled: true,
            spec,
        });
        let dst_rev = self.bump_revision(format!("add_modifier '{object_name}' type={mod_type}"));
        self.memory.provenance_history.push(ElementMappingRecord {
            operation_id: op_id,
            operation_name: format!("modifier.{}", mod_type.to_ascii_lowercase()),
            source_revision: src_rev,
            target_revision: dst_rev,
            element_kind: "vertex".to_string(),
            source_indices: (0..orig_v.min(256) as u32).collect(),
            target_indices: Vec::new(),
            status: CorrespondenceStatus::Split,
            notes: format!("Modifier {mod_type} attached to modifier stack."),
        });
        Ok(mod_id)
    }

    pub fn apply_modifiers(&mut self, object_name: &str) -> Result<usize, AetherError> {
        let obj = self
            .find_by_name_mut(object_name)
            .ok_or_else(|| AetherError::NotFound(format!("Object '{object_name}'")))?;
        let count = obj.modifiers.len();
        let (eval_m, _) = obj.evaluate_local_mesh();
        obj.source_mesh = eval_m;
        obj.modifiers.clear();
        self.bump_revision(format!("apply_modifiers '{object_name}' count={count}"));
        Ok(count)
    }

    pub fn apply_transform(&mut self, object_name: &str) -> Result<(), AetherError> {
        let obj=self.find_by_name(object_name).ok_or_else(||AetherError::NotFound(format!("Object '{object_name}'")))?;
        let id=obj.id;
        if !self.object_constraints.is_empty(){
            // Legacy raw transform apply cannot silently ignore active constraints
            // on the selected object, its ancestry or descendants.
            let mut queue=vec![id];let mut visited=std::collections::BTreeSet::new();
            while let Some(oid)=queue.pop(){
                if !visited.insert(oid){return Err(AetherError::InvalidInput("Cyclic apply transform hierarchy".into()))}
                if self.has_effective_object_constraints_in_ancestry(oid)?{return Err(AetherError::InvalidInput("Constrained apply transform requires explicit evaluated bake context".into()))}
                queue.extend(self.objects.values().filter(|o|o.parent==Some(oid)).map(|o|o.id));
            }
        }
        let is_empty=obj.object_type=="EMPTY"&&obj.source_mesh.vertices.is_empty()&&obj.source_mesh.edges.is_empty()&&obj.source_mesh.faces.is_empty();
        if obj.object_type!="MESH"&&!is_empty{return Err(AetherError::InvalidInput("Apply transform requires mesh or empty context; object data transform not modeled".into()))}
        if !is_empty&&self.mesh_users(obj.mesh_id)>1 {
            return Err(AetherError::InvalidInput("Cannot apply to multi-user mesh; make data single user explicitly".into()))
        }
        self.object_world_matrix(id)?;
        let mat=obj.transform.to_matrix();
        let children=self.objects.values().filter(|o|o.parent==Some(id)).map(|o|
            Ok((o.id,crate::join::exact_trs(mat.mul_mat(o.transform.to_matrix()))?)))
            .collect::<Result<Vec<_>,AetherError>>()?;
        if mat.m.iter().flatten().any(|v|!v.is_finite())||obj.source_mesh.vertices.iter().flatten().any(|v|!v.is_finite())||
            obj.source_mesh.faces.iter().flat_map(|f|&f.vertices).any(|&v|v as usize>=obj.source_mesh.vertices.len())||
            obj.source_mesh.shape_keys.iter().any(|k|k.offsets.len()!=obj.source_mesh.vertices.len()||k.offsets.iter().flatten().any(|v|!v.is_finite())) {
            return Err(AetherError::InvalidInput("Invalid apply transform source".into()))
        }
        let mut mesh=obj.source_mesh.transformed(mat);
        for key in &mut mesh.shape_keys {
            for offset in &mut key.offsets{*offset=mat.transform_vector(Vec3::from_array(*offset)).to_array();}
        }
        if mesh.vertices.iter().flatten().any(|v|!v.is_finite())||mesh.shape_keys.iter().flat_map(|k|k.offsets.iter().flatten()).any(|v|!v.is_finite()) {
            return Err(AetherError::InvalidInput("Invalid applied geometry".into()))
        }
        if obj.transform!=Transform::default(){mesh.analytical_source=None;}
        let obj=self.objects.get_mut(&id).unwrap();obj.source_mesh=mesh;obj.transform=Transform::default();
        self.memory.geometry_refs.insert(obj.name.clone(),format!("aether://mesh/{}/revision/{}",obj.mesh_id.0,self.revision.0+1));
        for (child,local) in children{self.objects.get_mut(&child).unwrap().transform=local;}
        self.semantics.clear_inferred();
        self.bump_revision(format!("apply_transform '{object_name}'"));Ok(())
    }

    pub fn join_objects(&mut self, target_name:&str,other_names:&[String])->Result<(),AetherError>{
        self.join_source_meshes(target_name,other_names)
    }

    pub fn edit_bmesh<F>(&mut self, object_name: &str, op_label: &str, f: F) -> Result<(), AetherError>
    where
        F: FnOnce(&mut BMesh),
    {
        let obj = self
            .find_by_name_mut(object_name)
            .ok_or_else(|| AetherError::NotFound(format!("Object '{object_name}'")))?;
        let mut bm = BMesh::from_mesh(&obj.source_mesh);
        f(&mut bm);
        obj.source_mesh = bm.to_mesh();
        self.bump_revision(format!("bmesh.{op_label} '{object_name}'"));
        Ok(())
    }

    pub fn add_bevel_modifier(
        &mut self,
        object_name: &str,
        width: f64,
        segments: u32,
    ) -> Result<ModifierId, AetherError> {
        if width <= 0.0 || !width.is_finite() {
            return Err(AetherError::InvalidInput("Bevel width must be positive and finite".into()));
        }
        self.add_modifier(
            object_name,
            "Bevel",
            ModifierSpec::Bevel {
                width,
                segments: segments.max(1),
                affect: "EDGES".to_string(),
            },
        )
    }

    pub fn triangulate_object(&mut self, object_name: &str, method: QuadSplitMethod) -> Result<(), AetherError> {
        self.edit_bmesh(object_name, "triangulate", |bm| bm.triangulate(method, 4))
    }

    pub fn translate_object(&mut self, object_name: &str, delta: [f64; 3]) -> Result<(), AetherError> {
        let obj = self
            .find_by_name_mut(object_name)
            .ok_or_else(|| AetherError::NotFound(format!("Object '{object_name}'")))?;
        let next: [f64;3]=std::array::from_fn(|i|obj.transform.location[i]+delta[i]);
        if next.iter().any(|v|!v.is_finite()) {return Err(AetherError::InvalidInput("Non-finite location".into()))}
        obj.transform.location=next;
        self.bump_revision(format!("translate '{object_name}' delta={delta:?}"));
        Ok(())
    }

    pub fn set_location(&mut self, object_name: &str, loc: [f64; 3]) -> Result<(), AetherError> {
        let obj = self
            .find_by_name_mut(object_name)
            .ok_or_else(|| AetherError::NotFound(format!("Object '{object_name}'")))?;
        if loc.iter().any(|v|!v.is_finite()) {return Err(AetherError::InvalidInput("Non-finite location".into()))}
        obj.transform.location = loc;
        self.bump_revision(format!("set_location '{object_name}' loc={loc:?}"));
        Ok(())
    }

    pub fn refresh_spatial_semantics(&mut self, touch_tol_m: f64) {
        // Compatibility wrapper: on invalid scene keep the previous coherent graph.
        let _ = self.refresh_spatial_semantics_checked(touch_tol_m);
    }

    pub fn refresh_spatial_semantics_checked(&mut self,touch_tol_m:f64)->Result<(),AetherError>{
        if !touch_tol_m.is_finite()||touch_tol_m<0. {
            return Err(AetherError::InvalidInput("Invalid spatial tolerance".into()))
        }
        let evals=if self.object_constraints.is_empty(){
            self.objects.values().map(|o|Ok((o.id,o.name.clone(),self.evaluate_object_world_mesh(o.id)?.0)))
                .collect::<Result<Vec<_>,AetherError>>()?
        }else{
            // Evaluate canonical matrices once, not recursively per object; no
            // request-local animation/parent inverse options are invented here.
            let mut rt=frame::FrameRuntime::default();
            rt.evaluate_demand(self,&frame::FrameOptions::default(),&frame::FrameDemand::default(),1)?;
            self.objects.values().map(|o|{
                let m=rt.matrix(o.id).ok_or_else(||AetherError::InvalidInput("Missing evaluated semantic matrix".into()))?;
                Ok((o.id,o.name.clone(),o.evaluate_local_mesh().0.transformed(m)))
            }).collect::<Result<Vec<_>,AetherError>>()?
        };
        let mut next=self.semantics.clone();
        next.clear_inferred();
        for i in 0..evals.len() {
            for j in i+1..evals.len() {
                next.infer_spatial_pair(evals[i].0,&evals[i].1,&evals[i].2,evals[j].0,&evals[j].1,&evals[j].2,touch_tol_m);
            }
        }
        self.semantics=next;
        Ok(())
    }

    pub fn diff(&self, other: &Scene) -> SceneDiff {
        let mut entries = Vec::new();
        // Object identity, not display name, survives rename and duplicate names.
        // Compare data including same-size topology, points, attributes, and modifiers.
        fn same_serialized<T:Serialize>(a:&T,b:&T)->bool {
            match (serde_json::to_vec(a),serde_json::to_vec(b)) { (Ok(a),Ok(b))=>a==b, _=>false }
        }
        for (id, ob) in &other.objects {
            if !self.objects.contains_key(id) {
                entries.push(SceneDiffEntry {
                    object_name: ob.name.clone(),
                    change: "added".into(),
                    details: vec![format!("verts={}", ob.source_mesh.vertices.len())],
                });
            }
        }
        for (id, oa) in &self.objects {
            match other.objects.get(id) {
                None => entries.push(SceneDiffEntry {
                    object_name: oa.name.clone(), change: "removed".into(), details: vec![],
                }),
                Some(ob) => {
                    let mut details=Vec::new();
                    if oa.name!=ob.name {details.push(format!("name: {} -> {}",oa.name,ob.name));}
                    if oa.transform!=ob.transform {details.push(format!("transform: {:?} -> {:?}",oa.transform,ob.transform));}
                    if !same_serialized(&(&oa.modifiers),&(&ob.modifiers)) {
                        details.push(format!("modifiers: {} -> {}",oa.modifiers.len(),ob.modifiers.len()));
                    }
                    if oa.mesh_id!=ob.mesh_id || !same_serialized(&(&oa.source_mesh),&(&ob.source_mesh)) {
                        details.push(format!("source mesh: ({}v/{}f) -> ({}v/{}f)",
                            oa.source_mesh.vertices.len(),oa.source_mesh.faces.len(),
                            ob.source_mesh.vertices.len(),ob.source_mesh.faces.len()));
                    }
                    if self.object_constraints.get(id)!=other.object_constraints.get(id){details.push("object constraints changed".into());}
                    if oa.parent!=ob.parent {details.push("parent changed".into());}
                    if oa.collection!=ob.collection {details.push("collection changed".into());}
                    if oa.object_type!=ob.object_type {details.push("object type changed".into());}
                    if oa.materials!=ob.materials {details.push("material slots changed".into());}
                    if oa.semantic_role!=ob.semantic_role {details.push("semantic role changed".into());}
                    if !same_serialized(&(self.edit_selections.get(id)),&(other.edit_selections.get(id))) {
                        details.push("edit selection changed".into());
                    }
                    if !details.is_empty() {
                        entries.push(SceneDiffEntry {object_name:ob.name.clone(),change:"modified".into(),details});
                    }
                }
            }
        }
        let mut scene_details=Vec::new();
        if self.name!=other.name {scene_details.push("scene name changed".into());}
        if self.frame!=other.frame {scene_details.push("frame changed".into());}
        if self.fps!=other.fps {scene_details.push("fps changed".into());}
        if !same_serialized(&(&self.semantics),&(&other.semantics)) {
            scene_details.push("semantic graph changed".into());
        }
        if !scene_details.is_empty() {
            entries.push(SceneDiffEntry{object_name:"@scene".into(),change:"modified".into(),details:scene_details});
        }
        SceneDiff {
            from_revision: self.revision,
            to_revision: other.revision,
            entries,
        }
    }

    /// Resolve minimum clearance between movable object `movable` and fixed object `fixed`
    /// along the dominant separation axis or provided direction vector (bounded iterations).
    pub fn resolve_minimum_clearance(
        &mut self,
        movable: &str,
        fixed: &str,
        min_clearance_m: f64,
        preferred_axis: [f64; 3],
        max_iters: usize,
    ) -> Result<(usize, f64), AetherError> {
        if !min_clearance_m.is_finite() || min_clearance_m<0. || max_iters==0 || max_iters>4096 ||
            preferred_axis.iter().any(|v|!v.is_finite()) {
            return Err(AetherError::InvalidInput("Invalid clearance inputs".into()))
        }
        let dir=Vec3::from_array(preferred_axis).try_normalize().unwrap_or(Vec3::X);
        let mov_id=self.find_by_name(movable).ok_or_else(||AetherError::NotFound(movable.into()))?.id;
        let fixed_id=self.find_by_name(fixed).ok_or_else(||AetherError::NotFound(fixed.into()))?.id;
        if !self.object_constraints.is_empty()&&(self.has_effective_object_constraints_in_ancestry(mov_id)?||self.has_effective_object_constraints_in_ancestry(fixed_id)?){
            return Err(AetherError::InvalidInput("Constrained clearance requires explicit evaluated solve context".into()))
        }
        // A fixed descendant would move together with the movable object.
        let mut current=Some(fixed_id);
        let mut visited=std::collections::BTreeSet::new();
        while let Some(id)=current {
            if id==mov_id || !visited.insert(id) {
                return Err(AetherError::InvalidInput("Fixed object is movable or its descendant/cycle".into()))
            }
            current=self.objects.get(&id).ok_or_else(||AetherError::InvalidInput("Missing parent".into()))?.parent;
        }
        let fixed_mesh=self.evaluate_object_world_mesh(fixed_id)?.0;
        let mov_mesh=self.evaluate_object_world_mesh(mov_id)?.0;
        let fixed_bvh=Bvh::from_mesh(&fixed_mesh);
        let fixed_bounds=fixed_mesh.bounds();
        if fixed_mesh.faces.is_empty() || mov_mesh.faces.is_empty() {
            return Err(AetherError::ConstraintError("Empty mesh during clearance check".into()))
        }
        let from_world=match self.objects[&mov_id].parent {
            Some(parent)=>self.object_world_matrix(parent)?.inverse_affine().ok_or_else(||AetherError::InvalidInput("Singular parent transform".into()))?,
            None=>aether_math::Mat4::IDENTITY,
        };
        // Query in world space, but publish only after convergence. Translation does
        // not change modifier-local geometry, or the evaluated fixed object.
        let mut displacement=Vec3::ZERO;
        for iter in 0..=max_iters {
            let evaluated=mov_mesh.transformed(aether_math::Mat4::from_translation(displacement));
            let mov_bvh=Bvh::from_mesh(&evaluated);
            let hit=mov_bvh.intersections_with(&fixed_bvh,0.,4);
            let step=if hit.intersecting {
                compute_escape_step(evaluated.bounds(),fixed_bounds,dir,min_clearance_m)
            }else if let Some(clr)=mov_bvh.clearance_to(&fixed_bvh){
                if clr.minimum_distance_m+1e-9>=min_clearance_m {
                    if iter>0 {
                        let local=from_world.transform_vector(displacement).to_array();
                        self.translate_object(movable,local)?;
                    }
                    return Ok((iter.max(1),clr.minimum_distance_m))
                }
                (min_clearance_m-clr.minimum_distance_m).max(1e-10)
            }else{
                return Err(AetherError::ConstraintError("Empty clearance geometry".into()))
            };
            if iter==max_iters{break}
            displacement=displacement+dir*step;
            if displacement.to_array().iter().any(|v|!v.is_finite()){break}
        }
        Err(AetherError::ConstraintError(format!("Failed to satisfy minimum clearance {min_clearance_m} m within {max_iters} moves")))
    }

    pub fn save_json(&self, path: &Path) -> Result<(), AetherError> {
        self.save_json_atomic(path)
    }

    pub fn load_json(path: &Path) -> Result<Self, AetherError> {
        let content = fs::read_to_string(path).map_err(|e| AetherError::IoError(e.to_string()))?;
        let scene:Self=serde_json::from_str(&content).map_err(|e|AetherError::IoError(e.to_string()))?;
        scene.validate_object_constraints()?;Ok(scene)
    }
}

fn compute_escape_step(
    mov: aether_math::Aabb,
    fixed: aether_math::Aabb,
    dir: Vec3,
    clearance: f64,
) -> f64 {
    let ax = dir.x.abs();
    let ay = dir.y.abs();
    let az = dir.z.abs();
    let target_max = if ax >= ay && ax >= az {
        if dir.x >= 0.0 {
            (fixed.max.x + clearance) - mov.min.x
        } else {
            mov.max.x - (fixed.min.x - clearance)
        }
    } else if ay >= az {
        if dir.y >= 0.0 {
            (fixed.max.y + clearance) - mov.min.y
        } else {
            mov.max.y - (fixed.min.y - clearance)
        }
    } else if dir.z >= 0.0 {
        (fixed.max.z + clearance) - mov.min.z
    } else {
        mov.max.z - (fixed.min.z - clearance)
    };
    (target_max / ax.max(ay).max(az)).max(0.01)
}

/// Re-export for compatibility with callers referencing `aether_scene::apply_bevel_chamfer`.
pub fn apply_bevel_chamfer(mesh: &Mesh, width: f64, segments: u32) -> (Mesh, String) {
    apply_bevel(mesh, width, segments)
}

#[derive(Debug, Default)]
pub struct TransactionManager {
    active_snapshot: Option<(String, Scene)>,
    undo_stack: Vec<Scene>,
    redo_stack: Vec<Scene>,
}

impl TransactionManager {
    pub fn begin(&mut self, label: impl Into<String>, scene: &Scene) -> Result<(), AetherError> {
        if self.active_snapshot.is_some() {
            return Err(AetherError::TransactionError("A transaction is already active".into()));
        }
        self.active_snapshot = Some((label.into(), scene.clone()));
        Ok(())
    }

    pub fn preview(&self, current: &Scene) -> Result<SceneDiff, AetherError> {
        let (_, snap) = self
            .active_snapshot
            .as_ref()
            .ok_or_else(|| AetherError::TransactionError("No active transaction".into()))?;
        Ok(snap.diff(current))
    }

    pub fn commit(&mut self, current: &Scene) -> Result<SceneDiff, AetherError> {
        let (_, snap) = self
            .active_snapshot
            .take()
            .ok_or_else(|| AetherError::TransactionError("No active transaction".into()))?;
        let d = snap.diff(current);
        self.undo_stack.push(snap);
        self.redo_stack.clear();
        Ok(d)
    }

    pub fn rollback(&mut self) -> Result<Scene, AetherError> {
        let (_, snap) = self
            .active_snapshot
            .take()
            .ok_or_else(|| AetherError::TransactionError("No active transaction".into()))?;
        Ok(snap)
    }

    pub fn undo(&mut self, current: &Scene) -> Option<Scene> {
        if self.is_active() {return None}
        let prev = self.undo_stack.pop()?;
        self.redo_stack.push(current.clone());
        Some(prev)
    }

    pub fn redo(&mut self, current: &Scene) -> Option<Scene> {
        if self.is_active() {return None}
        let next = self.redo_stack.pop()?;
        self.undo_stack.push(current.clone());
        Some(next)
    }

    pub fn is_active(&self) -> bool {
        self.active_snapshot.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use aether_geometry::TopologyGraph;

    #[test]
    fn beveled_cube_is_closed_watertight_manifold() {
        let cube = Mesh::create_box("Cube", [2.0, 2.0, 2.0]);
        let (bev, _) = apply_bevel_chamfer(&cube, 0.2, 1);
        assert_eq!(bev.vertices.len(), 24);
        assert_eq!(bev.faces.len(), 26); // 6 main + 12 edge quads + 8 corner tris
        let topo = TopologyGraph::from_mesh(&bev);
        assert!(topo.is_watertight_manifold(), "summary={:?}", topo.summary());
        assert_eq!(topo.euler_characteristic, 2);
        // Volume must be strictly less than original 8.0 m^3
        assert!(bev.signed_volume() > 6.5 && bev.signed_volume() < 8.0, "vol={}", bev.signed_volume());
    }

    #[test]
    fn transaction_rollback_and_save_reload_round_trip() {
        let mut scene = Scene::new("Test");
        scene.add_object("Cube", Mesh::create_box("Cube", [2.0, 2.0, 2.0]), Transform::default());
        let mut tx = TransactionManager::default();
        tx.begin("move", &scene).unwrap();
        scene.translate_object("Cube", [1.0, 0.0, 0.0]).unwrap();
        let diff = tx.preview(&scene).unwrap();
        assert_eq!(diff.entries.len(), 1);
        scene = tx.rollback().unwrap();
        assert_eq!(scene.find_by_name("Cube").unwrap().transform.location, [0.0, 0.0, 0.0]);

        let tmp = std::env::temp_dir().join("aether_roundtrip_test.aether.json");
        scene.save_json(&tmp).unwrap();
        let loaded = Scene::load_json(&tmp).unwrap();
        assert_eq!(loaded.objects.len(), 1);
        assert_eq!(loaded.find_by_name("Cube").unwrap().source_mesh.vertices.len(), 8);
        let _ = std::fs::remove_file(tmp);
    }
}
