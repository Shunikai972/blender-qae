#![forbid(unsafe_code)]
//! Core identifiers, coordinate conventions, numeric precision metadata,
//! provenance tracking, response envelopes, and persistent project memory.
//!
//! Conventions follow Blender 5.2.2 LTS (`source/blender/makesdna/DNA_ID.h`):
//! right-handed coordinate system, `+Z` up, `-Y` forward, meters.

pub mod assets;
pub mod cpu_caps;
pub mod datatoc;
pub mod i18n;
pub mod mo_catalog;
pub mod plural;
pub mod ocio_lut;
pub use assets::{AssetCatalog, AssetEntry};
pub use cpu_caps::CpuCaps;
pub use datatoc::encode_datatoc_rust;
pub use i18n::{Locale, Translator};
pub use mo_catalog::MoCatalog;
pub use ocio_lut::Lut3D;

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

macro_rules! define_id {
    ($name:ident, $prefix:expr) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        pub struct $name(pub u64);

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                write!(f, "{}:{}", $prefix, self.0)
            }
        }
    };
}

define_id!(SceneId, "scene");
define_id!(ObjectId, "obj");
define_id!(MeshId, "mesh");
define_id!(RegionId, "region");
define_id!(MaterialId, "mat");
define_id!(ModifierId, "mod");
define_id!(NodeId, "node");
define_id!(BoneId, "bone");
define_id!(AnimationId, "anim");
define_id!(ConstraintId, "cst");
define_id!(OperationId, "op");
define_id!(RevisionId, "rev");

/// Deterministic monotonic ID generator persisted with the scene/project.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct IdAllocator {
    next: u64,
}

impl Default for IdAllocator {
    fn default() -> Self {
        Self { next: 1 }
    }
}

impl IdAllocator {
    pub fn next_raw(&mut self) -> u64 {
        let id = self.next;
        self.next += 1;
        id
    }

    pub fn peek_next(&self) -> u64 {
        self.next
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum CoordinateSpace {
    Local,
    World,
    Camera,
    Screen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum LengthUnit {
    Meters,
    Centimeters,
    Millimeters,
}

impl LengthUnit {
    pub fn from_meters(self, value: f64) -> f64 {
        match self {
            LengthUnit::Meters => value,
            LengthUnit::Centimeters => value * 100.0,
            LengthUnit::Millimeters => value * 1000.0,
        }
    }

    pub fn to_meters(self, value: f64) -> f64 {
        match self {
            LengthUnit::Meters => value,
            LengthUnit::Centimeters => value / 100.0,
            LengthUnit::Millimeters => value / 1000.0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CoordinateSystemSpec {
    pub handedness: String,
    pub up_axis: String,
    pub forward_axis: String,
    pub base_unit: LengthUnit,
}

impl Default for CoordinateSystemSpec {
    fn default() -> Self {
        Self {
            handedness: "right_handed".to_string(),
            up_axis: "+Z".to_string(),
            forward_axis: "-Y".to_string(),
            base_unit: LengthUnit::Meters,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum NumericPrecision {
    F32,
    F64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Certainty {
    Exact,
    Approximate,
    Estimated,
    Indeterminate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RepresentationStage {
    Source,
    Procedural,
    Evaluated,
    Animated,
    Simulated,
    Render,
}

/// Metadata attached to every AI perception answer so geometry truth is never confused
/// with approximations or stale revisions.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResponseMetadata {
    pub scene_revision: RevisionId,
    pub object_id: Option<ObjectId>,
    pub frame: f64,
    pub representation: RepresentationStage,
    pub coordinate_space: CoordinateSpace,
    pub units: LengthUnit,
    pub precision: NumericPrecision,
    pub method: String,
    pub tolerance: f64,
    pub certainty: Certainty,
    pub backend: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ResponseEnvelope<T> {
    pub meta: ResponseMetadata,
    pub data: T,
}

impl<T> ResponseEnvelope<T> {
    pub fn new(meta: ResponseMetadata, data: T) -> Self {
        Self { meta, data }
    }
}

/// Tracks element correspondence across topological edits (bevel, boolean, subdivision, remesh).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CorrespondenceStatus {
    Preserved,
    Split,
    Merged,
    Invalidated,
    Ambiguous,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ElementMappingRecord {
    pub operation_id: OperationId,
    pub operation_name: String,
    pub source_revision: RevisionId,
    pub target_revision: RevisionId,
    pub element_kind: String,
    pub source_indices: Vec<u32>,
    pub target_indices: Vec<u32>,
    pub status: CorrespondenceStatus,
    pub notes: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DiagnosticEntry {
    pub id: String,
    pub severity: String,
    pub object_name: Option<String>,
    pub message: String,
    pub position: Option<[f64; 3]>,
    pub resolved: bool,
}

/// Persistent project memory storing creation intents, constraints, decisions, and diagnostics.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProjectMemory {
    pub intents: Vec<String>,
    pub artistic_constraints: Vec<String>,
    pub modeling_decisions: Vec<String>,
    pub proportions: BTreeMap<String, f64>,
    pub modification_log: Vec<String>,
    pub diagnostics: Vec<DiagnosticEntry>,
    pub remaining_goals: Vec<String>,
    pub geometry_refs: BTreeMap<String, String>,
    pub provenance_history: Vec<ElementMappingRecord>,
}

impl ProjectMemory {
    pub fn record_decision(&mut self, decision: impl Into<String>) {
        self.modeling_decisions.push(decision.into());
    }

    pub fn record_modification(&mut self, entry: impl Into<String>) {
        self.modification_log.push(entry.into());
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AetherError {
    NotFound(String),
    InvalidInput(String),
    ParseError(String),
    TransactionError(String),
    IoError(String),
    BridgeError(String),
    ConstraintError(String),
}

impl fmt::Display for AetherError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AetherError::NotFound(m) => write!(f, "NotFound: {m}"),
            AetherError::InvalidInput(m) => write!(f, "InvalidInput: {m}"),
            AetherError::ParseError(m) => write!(f, "ParseError: {m}"),
            AetherError::TransactionError(m) => write!(f, "TransactionError: {m}"),
            AetherError::IoError(m) => write!(f, "IoError: {m}"),
            AetherError::BridgeError(m) => write!(f, "BridgeError: {m}"),
            AetherError::ConstraintError(m) => write!(f, "ConstraintError: {m}"),
        }
    }
}

impl std::error::Error for AetherError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn id_allocator_is_deterministic() {
        let mut alloc = IdAllocator::default();
        assert_eq!(ObjectId(alloc.next_raw()).to_string(), "obj:1");
        assert_eq!(MeshId(alloc.next_raw()).to_string(), "mesh:2");
        assert_eq!(alloc.peek_next(), 3);
    }

    #[test]
    fn unit_conversions_round_trip() {
        let m = 0.005_f64;
        let mm = LengthUnit::Millimeters.from_meters(m);
        assert!((mm - 5.0).abs() < 1e-12);
        assert!((LengthUnit::Millimeters.to_meters(mm) - m).abs() < 1e-12);
    }

    #[test]
    fn project_memory_serializes_losslessly() {
        let mut mem = ProjectMemory::default();
        mem.intents.push("Build bevelled test cube".into());
        mem.proportions.insert("cube_size_m".into(), 2.0);
        let json = serde_json::to_string(&mem).unwrap();
        let back: ProjectMemory = serde_json::from_str(&json).unwrap();
        assert_eq!(back.intents, mem.intents);
        assert_eq!(back.proportions.get("cube_size_m"), Some(&2.0));
    }

    #[test]
    fn asset_catalog_registers_and_searches() {
        let mut cat = AssetCatalog::default();
        cat.register(AssetEntry {
            id: "uuid-001".into(),
            name: "OakChair".into(),
            datablock_type: "Object".into(),
            catalog_path: "Furniture/Seating".into(),
            description: "Low-poly oak dining chair".into(),
            tags: vec!["wood".into(), "furniture".into()],
            source_file: "library.blend".into(),
        });
        assert_eq!(cat.search("oak", Some("wood")).len(), 1);
        assert!(cat.search("oak", Some("metal")).is_empty());
        assert_eq!(cat.search("seating", None).len(), 1);
        let j = serde_json::to_string(&cat).unwrap();
        let back: AssetCatalog = serde_json::from_str(&j).unwrap();
        assert_eq!(back.assets.len(), 1);
    }

    #[test]
    fn cpu_caps_datatoc_and_i18n_work() {
        let caps = CpuCaps::detect();
        assert!(caps.logical_cores >= 1);
        assert!(caps.recommended_simd_width_f32() >= 1);
        let src = encode_datatoc_rust("icon.png", &[0x89, 0x50, 0x4E, 0x47]);
        assert!(src.contains("DATATOC_ICON_PNG_SIZE: usize = 4"));
        assert!(src.contains("0x89, 0x50, 0x4E, 0x47"));
        let tr = Translator::with_defaults(Locale::FrFr);
        assert_eq!(tr.translate("Object Mode"), "Mode Objet");
        assert_eq!(tr.translate("UnknownKey"), "UnknownKey");
    }
}
