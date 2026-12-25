#![forbid(unsafe_code)]
//! Auto-generated & queryable Blender 5.2.2 LTS RNA type registry (`4 012` real structs).
//! Source: `mapping/blender_runtime_introspection.json` via `tools/generate_rna_rs.py`.

pub mod generated_props;
pub mod runtime;
pub mod generated_structs;
pub use generated_props::{RnaPropInfo, RNA_CORE_PROPS};
pub use generated_structs::{BLENDER_RNA_VERSION, RNA_STRUCTS};

use serde::Serialize;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct RnaStructInfo {
    pub identifier: &'static str,
    pub name: &'static str,
    pub base: Option<&'static str>,
    pub property_count: u32,
    pub function_count: u32,
    pub description: &'static str,
}

// Lazy indexes preserve the generated registry's public shape, first-match
// semantics and declaration order. No generated metadata is changed.
static STRUCT_INDEX:OnceLock<HashMap<&'static str,&'static RnaStructInfo>>=OnceLock::new();
#[derive(Default)]
struct PropertyGroup {
    ordered:Vec<&'static RnaPropInfo>,
    by_id:HashMap<&'static str,&'static RnaPropInfo>,
}
static PROPERTY_INDEX:OnceLock<HashMap<&'static str,PropertyGroup>>=OnceLock::new();
fn structs_by_id()->&'static HashMap<&'static str,&'static RnaStructInfo>{
    STRUCT_INDEX.get_or_init(||{
        let mut map=HashMap::with_capacity(RNA_STRUCTS.len());
        for s in RNA_STRUCTS{map.entry(s.identifier).or_insert(s);}
        map
    })
}
fn property_groups()->&'static HashMap<&'static str,PropertyGroup>{
    PROPERTY_INDEX.get_or_init(||{
        let mut map:HashMap<&'static str,PropertyGroup>=HashMap::new();
        for p in RNA_CORE_PROPS{
            let group=map.entry(p.struct_id).or_default();
            group.ordered.push(p);
            group.by_id.entry(p.id).or_insert(p);
        }
        map
    })
}

pub fn count() -> usize {
    RNA_STRUCTS.len()
}

pub fn get_struct(identifier: &str) -> Option<&'static RnaStructInfo> {
    structs_by_id().get(identifier).copied()
}

pub fn ancestors(identifier: &str) -> Vec<&'static str> {
    let mut chain = Vec::new();
    let mut cur = get_struct(identifier).and_then(|s| s.base);
    let mut guard = 0usize;
    while let Some(b) = cur {
        chain.push(b);
        cur = get_struct(b).and_then(|s| s.base);
        guard += 1;
        if guard > 32 {
            break;
        }
    }
    chain
}

pub fn is_subtype_of(identifier: &str, target_base: &str) -> bool {
    identifier == target_base || ancestors(identifier).contains(&target_base)
}

pub fn subtypes_of(base: &str) -> Vec<&'static RnaStructInfo> {
    RNA_STRUCTS.iter().filter(|s| s.base == Some(base)).collect()
}

pub fn search(query: &str, limit: usize) -> Vec<&'static RnaStructInfo> {
    let q = query.to_ascii_lowercase();
    RNA_STRUCTS
        .iter()
        .filter(|s| {
            q.is_empty()
                || s.identifier.to_ascii_lowercase().contains(&q)
                || s.name.to_ascii_lowercase().contains(&q)
                || s.description.to_ascii_lowercase().contains(&q)
        })
        .take(limit)
        .collect()
}

pub fn total_properties_declared() -> u64 {
    RNA_STRUCTS.iter().map(|s| s.property_count as u64).sum()
}

pub fn total_functions_declared() -> u64 {
    RNA_STRUCTS.iter().map(|s| s.function_count as u64).sum()
}

pub fn properties_of(struct_id: &str) -> Vec<&'static RnaPropInfo> {
    property_groups().get(struct_id).map(|p|p.ordered.clone()).unwrap_or_default()
}

pub fn get_property(struct_id: &str, prop_id: &str) -> Option<&'static RnaPropInfo> {
    property_groups().get(struct_id)?.by_id.get(prop_id).copied()
}

pub fn validate_float_prop(struct_id: &str, prop_id: &str, value: f64) -> Result<f64, String> {
    let p = get_property(struct_id, prop_id).ok_or_else(|| format!("Unknown RNA property {struct_id}.{prop_id}"))?;
    if p.readonly {
        return Err(format!("{struct_id}.{prop_id} is readonly"));
    }
    if p.prop_type != "FLOAT" && p.prop_type != "INT" {
        return Err(format!("{struct_id}.{prop_id} is type {}, expected numeric", p.prop_type));
    }
    if !value.is_finite() || (p.prop_type == "INT" && value.fract()!=0.0) {
        return Err(format!("Invalid numeric value for {struct_id}.{prop_id}"));
    }
    if let Some(mn) = p.min {
        if value < mn {
            return Err(format!("{struct_id}.{prop_id}={value} below hard_min {mn}"));
        }
    }
    if let Some(mx) = p.max {
        if value > mx {
            return Err(format!("{struct_id}.{prop_id}={value} above hard_max {mx}"));
        }
    }
    Ok(value)
}

pub fn validate_enum_prop(struct_id: &str, prop_id: &str, item: &str) -> Result<&'static str, String> {
    let p = get_property(struct_id, prop_id).ok_or_else(|| format!("Unknown RNA property {struct_id}.{prop_id}"))?;
    if p.prop_type != "ENUM" {
        return Err(format!("{struct_id}.{prop_id} is type {}, expected ENUM", p.prop_type));
    }
    p.enum_items.iter().copied().find(|&e| e == item).ok_or_else(|| {
        format!("Invalid enum '{item}' for {struct_id}.{prop_id}; allowed: {:?}", p.enum_items)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lazy_index_preserves_all_first_matches_and_order(){
        let mut structs=std::collections::HashSet::new();
        for s in RNA_STRUCTS{
            if structs.insert(s.identifier){assert!(std::ptr::eq(s,get_struct(s.identifier).unwrap()))}
        }
        assert!(get_struct("__unknown__").is_none());
        assert!(ancestors("__unknown__").is_empty());
        let mut seen:std::collections::HashSet<(&str,&str)>=std::collections::HashSet::new();
        let mut groups:HashMap<&str,Vec<&RnaPropInfo>>=HashMap::new();
        for p in RNA_CORE_PROPS{
            if seen.insert((p.struct_id,p.id)){
                assert!(std::ptr::eq(p,get_property(p.struct_id,p.id).unwrap()));
            }
            groups.entry(p.struct_id).or_default().push(p);
        }
        for (s,group) in groups{
            assert!(properties_of(s).iter().zip(&group).all(|(a,b)|std::ptr::eq(*a,*b)));
            assert_eq!(properties_of(s).len(),group.len());
        }
        assert!(get_property("Object","__nonexistent__").is_none());
        assert!(properties_of("__unknown__").is_empty());
        assert!(is_subtype_of("BevelModifier","Modifier"));
        assert!(validate_float_prop("SubsurfModifier","levels",2.5).is_err());
        assert!(validate_float_prop("BevelModifier","width",f64::NAN).is_err());
    }

    #[test]
    fn rna_registry_contains_all_blender_522_structs_with_inheritance() {
        assert_eq!(count(), 4012);
        let obj = get_struct("Object").expect("Object RNA struct present");
        assert!(obj.property_count > 20);
        assert!(is_subtype_of("Object", "ID"));
        assert!(is_subtype_of("BevelModifier", "Modifier"));
        assert!(subtypes_of("Modifier").len() >= 50);
        assert!(!search("ShaderNode", 10).is_empty());
        assert!(total_properties_declared() > 5000);
    }

    #[test]
    fn rna_core_properties_validate_ranges_and_enums() {
        assert_eq!(RNA_CORE_PROPS.len(), 76856);
        assert!(validate_float_prop("BevelModifier", "width", 0.25).is_ok());
        assert!(validate_float_prop("BevelModifier", "width", -1.0).is_err());
        assert!(validate_enum_prop("BevelModifier", "offset_type", "OFFSET").is_ok());
        assert!(validate_enum_prop("BevelModifier", "offset_type", "NOPE").is_err());
        assert!(validate_float_prop("SubsurfModifier", "levels", 2.0).is_ok());
        assert!(validate_float_prop("SubsurfModifier", "levels", 99.0).is_err());
    }
}
