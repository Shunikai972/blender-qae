#![forbid(unsafe_code)]
//! Auto-generated & queryable Blender 5.2.2 LTS RNA type registry (`4 012` real structs).
//! Source: `mapping/blender_runtime_introspection.json` via `tools/generate_rna_rs.py`.

pub mod generated_props;
pub mod runtime;
pub mod generated_structs;
pub use generated_props::{RnaPropInfo, RNA_CORE_PROPS};
pub use generated_structs::{BLENDER_RNA_VERSION, RNA_STRUCTS};

use serde::Serialize;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct RnaStructInfo {
    pub identifier: &'static str,
    pub name: &'static str,
    pub base: Option<&'static str>,
    pub property_count: u32,
    pub function_count: u32,
    pub description: &'static str,
}

pub fn count() -> usize {
    RNA_STRUCTS.len()
}

pub fn get_struct(identifier: &str) -> Option<&'static RnaStructInfo> {
    RNA_STRUCTS.iter().find(|s| s.identifier == identifier)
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
    RNA_CORE_PROPS.iter().filter(|p| p.struct_id == struct_id).collect()
}

pub fn get_property(struct_id: &str, prop_id: &str) -> Option<&'static RnaPropInfo> {
    RNA_CORE_PROPS.iter().find(|p| p.struct_id == struct_id && p.id == prop_id)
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
