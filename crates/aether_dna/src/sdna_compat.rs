#![forbid(unsafe_code)]
//! Pure-Rust SDNA schema-evolution, pointer-width (32<->64-bit), and endianness (LE<->BE)
//! struct reconstruction modeled on `source/blender/makesdna/intern/dna_genfile.cc`
//! (`DNA_struct_reconstruct`).

use super::{SdnaField, SdnaSchema};
use aether_core::AetherError;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Summary of field mappings performed during SDNA struct reconstruction.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconstructReport {
    pub copied_fields: usize,
    pub widened_fields: usize,
    pub narrowed_fields: usize,
    pub zeroed_added_fields: usize,
    pub dropped_removed_fields: usize,
    pub converted_pointers: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Prim {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    I64,
    U64,
    F32,
    F64,
}

impl Prim {
    fn from_sdna(type_name: &str) -> Option<Self> {
        Some(match type_name {
            "char" => Self::I8,
            "uchar" | "uint8_t" => Self::U8,
            "int8_t" => Self::I8,
            "short" | "int16_t" => Self::I16,
            "ushort" | "uint16_t" => Self::U16,
            "int" | "int32_t" => Self::I32,
            "uint" | "uint32_t" => Self::U32,
            "int64_t" | "long" => Self::I64,
            "uint64_t" | "ulong" => Self::U64,
            "float" => Self::F32,
            "double" => Self::F64,
            _ => return None,
        })
    }

    fn size(self) -> usize {
        match self {
            Self::I8 | Self::U8 => 1,
            Self::I16 | Self::U16 => 2,
            Self::I32 | Self::U32 | Self::F32 => 4,
            Self::I64 | Self::U64 | Self::F64 => 8,
        }
    }

    fn read_val(self, src: &[u8], off: usize, le: bool) -> Result<ScalarVal, AetherError> {
        let s = src
            .get(off..off.checked_add(self.size()).ok_or_else(|| AetherError::ParseError("SDNA offset overflow".into()))?)
            .ok_or_else(|| AetherError::ParseError("SDNA field read out of bounds".into()))?;
        Ok(match self {
            Self::I8 => ScalarVal::Int(s[0] as i8 as i128),
            Self::U8 => ScalarVal::Int(s[0] as i128),
            Self::I16 => ScalarVal::Int(if le { i16::from_le_bytes(s.try_into().unwrap()) } else { i16::from_be_bytes(s.try_into().unwrap()) } as i128),
            Self::U16 => ScalarVal::Int(if le { u16::from_le_bytes(s.try_into().unwrap()) } else { u16::from_be_bytes(s.try_into().unwrap()) } as i128),
            Self::I32 => ScalarVal::Int(if le { i32::from_le_bytes(s.try_into().unwrap()) } else { i32::from_be_bytes(s.try_into().unwrap()) } as i128),
            Self::U32 => ScalarVal::Int(if le { u32::from_le_bytes(s.try_into().unwrap()) } else { u32::from_be_bytes(s.try_into().unwrap()) } as i128),
            Self::I64 => ScalarVal::Int(if le { i64::from_le_bytes(s.try_into().unwrap()) } else { i64::from_be_bytes(s.try_into().unwrap()) } as i128),
            Self::U64 => ScalarVal::Int(if le { u64::from_le_bytes(s.try_into().unwrap()) } else { u64::from_be_bytes(s.try_into().unwrap()) } as i128),
            Self::F32 => ScalarVal::Float(if le { f32::from_le_bytes(s.try_into().unwrap()) } else { f32::from_be_bytes(s.try_into().unwrap()) } as f64),
            Self::F64 => ScalarVal::Float(if le { f64::from_le_bytes(s.try_into().unwrap()) } else { f64::from_be_bytes(s.try_into().unwrap()) }),
        })
    }

    fn write_val(self, dst: &mut [u8], off: usize, le: bool, v: ScalarVal) -> Result<(), AetherError> {
        let d = dst
            .get_mut(off..off.checked_add(self.size()).ok_or_else(|| AetherError::ParseError("SDNA offset overflow".into()))?)
            .ok_or_else(|| AetherError::ParseError("SDNA field write out of bounds".into()))?;
        let put = |d: &mut [u8], b: &[u8]| d.copy_from_slice(b);
        match (self, v) {
            (Self::I8, ScalarVal::Int(i)) => {
                let c = i8::try_from(i).map_err(|_| AetherError::InvalidInput("SDNA i8 narrowing overflow".into()))?;
                d[0] = c as u8;
            }
            (Self::U8, ScalarVal::Int(i)) => {
                let c = u8::try_from(i).map_err(|_| AetherError::InvalidInput("SDNA u8 narrowing overflow".into()))?;
                d[0] = c;
            }
            (Self::I16, ScalarVal::Int(i)) => {
                let c = i16::try_from(i).map_err(|_| AetherError::InvalidInput("SDNA i16 narrowing overflow".into()))?;
                put(d, &(if le { c.to_le_bytes() } else { c.to_be_bytes() }));
            }
            (Self::U16, ScalarVal::Int(i)) => {
                let c = u16::try_from(i).map_err(|_| AetherError::InvalidInput("SDNA u16 narrowing overflow".into()))?;
                put(d, &(if le { c.to_le_bytes() } else { c.to_be_bytes() }));
            }
            (Self::I32, ScalarVal::Int(i)) => {
                let c = i32::try_from(i).map_err(|_| AetherError::InvalidInput("SDNA i32 narrowing overflow".into()))?;
                put(d, &(if le { c.to_le_bytes() } else { c.to_be_bytes() }));
            }
            (Self::U32, ScalarVal::Int(i)) => {
                let c = u32::try_from(i).map_err(|_| AetherError::InvalidInput("SDNA u32 narrowing overflow".into()))?;
                put(d, &(if le { c.to_le_bytes() } else { c.to_be_bytes() }));
            }
            (Self::I64, ScalarVal::Int(i)) => {
                let c = i64::try_from(i).map_err(|_| AetherError::InvalidInput("SDNA i64 narrowing overflow".into()))?;
                put(d, &(if le { c.to_le_bytes() } else { c.to_be_bytes() }));
            }
            (Self::U64, ScalarVal::Int(i)) => {
                let c = u64::try_from(i).map_err(|_| AetherError::InvalidInput("SDNA u64 narrowing overflow".into()))?;
                put(d, &(if le { c.to_le_bytes() } else { c.to_be_bytes() }));
            }
            (Self::F32, ScalarVal::Float(f)) => {
                let c = f as f32;
                put(d, &(if le { c.to_le_bytes() } else { c.to_be_bytes() }));
            }
            (Self::F64, ScalarVal::Float(f)) => {
                put(d, &(if le { f.to_le_bytes() } else { f.to_be_bytes() }));
            }
            (Self::F32, ScalarVal::Int(i)) => {
                let c = i as f32;
                put(d, &(if le { c.to_le_bytes() } else { c.to_be_bytes() }));
            }
            (Self::F64, ScalarVal::Int(i)) => {
                let c = i as f64;
                put(d, &(if le { c.to_le_bytes() } else { c.to_be_bytes() }));
            }
            (int_p, ScalarVal::Float(f)) => {
                if !f.is_finite() {
                    return Err(AetherError::InvalidInput("SDNA non-finite float to int".into()));
                }
                return int_p.write_val(d, 0, le, ScalarVal::Int(f as i128));
            }
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Copy)]
enum ScalarVal {
    Int(i128),
    Float(f64),
}

fn read_ptr_checked(bytes: &[u8], off: usize, ptr_size: u8, le: bool) -> Result<u64, AetherError> {
    let sz = ptr_size as usize;
    let s = bytes
        .get(off..off.checked_add(sz).ok_or_else(|| AetherError::ParseError("SDNA ptr offset overflow".into()))?)
        .ok_or_else(|| AetherError::ParseError("SDNA ptr read out of bounds".into()))?;
    Ok(if sz == 4 {
        (if le { u32::from_le_bytes(s.try_into().unwrap()) } else { u32::from_be_bytes(s.try_into().unwrap()) }) as u64
    } else {
        if le { u64::from_le_bytes(s.try_into().unwrap()) } else { u64::from_be_bytes(s.try_into().unwrap()) }
    })
}

fn write_ptr_checked(dst: &mut [u8], off: usize, ptr_size: u8, le: bool, val: u64) -> Result<(), AetherError> {
    let sz = ptr_size as usize;
    let d = dst
        .get_mut(off..off.checked_add(sz).ok_or_else(|| AetherError::ParseError("SDNA ptr offset overflow".into()))?)
        .ok_or_else(|| AetherError::ParseError("SDNA ptr write out of bounds".into()))?;
    if sz == 4 {
        let narrowed = u32::try_from(val)
            .map_err(|_| AetherError::InvalidInput(format!("SDNA 64->32 pointer truncation: {val:#x}")))?;
        d.copy_from_slice(&(if le { narrowed.to_le_bytes() } else { narrowed.to_be_bytes() }));
    } else {
        d.copy_from_slice(&(if le { val.to_le_bytes() } else { val.to_be_bytes() }));
    }
    Ok(())
}

fn field_elem_count(f: &SdnaField, elem_sz: usize) -> Result<usize, AetherError> {
    if elem_sz == 0 || f.size % elem_sz != 0 {
        return Err(AetherError::ParseError(format!(
            "SDNA field '{}' size {} not divisible by elem size {}",
            f.raw_name, f.size, elem_sz
        )));
    }
    Ok(f.size / elem_sz)
}

fn reconstruct_inner(
    src_schema: &SdnaSchema,
    src_ptr_size: u8,
    src_le: bool,
    src_struct_name: &str,
    src_bytes: &[u8],
    dst_schema: &SdnaSchema,
    dst_ptr_size: u8,
    dst_le: bool,
    dst_struct_name: &str,
    depth: usize,
) -> Result<(Vec<u8>, ReconstructReport), AetherError> {
    if depth > 16 {
        return Err(AetherError::ParseError("SDNA nested struct recursion limit".into()));
    }
    if !matches!(src_ptr_size, 4 | 8) || !matches!(dst_ptr_size, 4 | 8) {
        return Err(AetherError::InvalidInput("SDNA pointer size must be 4 or 8".into()));
    }
    let src_s = src_schema
        .get_struct(src_struct_name)
        .ok_or_else(|| AetherError::ParseError(format!("missing source SDNA struct '{src_struct_name}'")))?;
    let dst_s = dst_schema
        .get_struct(dst_struct_name)
        .ok_or_else(|| AetherError::ParseError(format!("missing target SDNA struct '{dst_struct_name}'")))?;
    if src_bytes.len() < src_s.size {
        return Err(AetherError::ParseError(format!(
            "truncated source struct '{src_struct_name}': got {}, need {}",
            src_bytes.len(),
            src_s.size
        )));
    }
    if dst_s.size > 16 * 1024 * 1024 {
        return Err(AetherError::InvalidInput("target SDNA struct exceeds limit".into()));
    }
    let mut dst = vec![0u8; dst_s.size];
    let mut rep = ReconstructReport::default();
    let mut matched_src = BTreeSet::<String>::new();

    for df in &dst_s.fields {
        let Some(sf) = src_s.field(&df.field_name) else {
            rep.zeroed_added_fields += 1;
            continue;
        };
        matched_src.insert(sf.field_name.clone());
        if sf.is_pointer && df.is_pointer {
            let scnt = field_elem_count(sf, src_ptr_size as usize)?;
            let dcnt = field_elem_count(df, dst_ptr_size as usize)?;
            for i in 0..scnt.min(dcnt) {
                let p = read_ptr_checked(src_bytes, sf.offset + i * src_ptr_size as usize, src_ptr_size, src_le)?;
                write_ptr_checked(&mut dst, df.offset + i * dst_ptr_size as usize, dst_ptr_size, dst_le, p)?;
                rep.converted_pointers += 1;
            }
            rep.copied_fields += 1;
            continue;
        }
        if sf.is_pointer != df.is_pointer {
            rep.zeroed_added_fields += 1;
            continue;
        }
        if sf.type_name == "char" && df.type_name == "char" && (sf.size > 1 || df.size > 1) {
            let n = sf.size.min(df.size);
            let s_sl = src_bytes
                .get(sf.offset..sf.offset + n)
                .ok_or_else(|| AetherError::ParseError("SDNA char array out of bounds".into()))?;
            let d_sl = dst
                .get_mut(df.offset..df.offset + n)
                .ok_or_else(|| AetherError::ParseError("SDNA dst char array out of bounds".into()))?;
            d_sl.copy_from_slice(s_sl);
            if df.size > sf.size {
                rep.widened_fields += 1;
            } else if df.size < sf.size {
                rep.narrowed_fields += 1;
            }
            rep.copied_fields += 1;
            continue;
        }
        if let (Some(sp), Some(dp)) = (Prim::from_sdna(&sf.type_name), Prim::from_sdna(&df.type_name)) {
            let scnt = field_elem_count(sf, sp.size())?;
            let dcnt = field_elem_count(df, dp.size())?;
            for i in 0..scnt.min(dcnt) {
                let v = sp.read_val(src_bytes, sf.offset + i * sp.size(), src_le)?;
                dp.write_val(&mut dst, df.offset + i * dp.size(), dst_le, v)?;
            }
            if sp != dp {
                if dp.size() > sp.size() {
                    rep.widened_fields += 1;
                } else if dp.size() < sp.size() {
                    rep.narrowed_fields += 1;
                }
            }
            rep.copied_fields += 1;
            continue;
        }
        if let (Some(sn), Some(dn)) = (src_schema.get_struct(&sf.type_name), dst_schema.get_struct(&df.type_name)) {
            let scnt = field_elem_count(sf, sn.size)?;
            let dcnt = field_elem_count(df, dn.size)?;
            for i in 0..scnt.min(dcnt) {
                let sub_src = src_bytes
                    .get(sf.offset + i * sn.size..sf.offset + (i + 1) * sn.size)
                    .ok_or_else(|| AetherError::ParseError("SDNA nested source out of bounds".into()))?;
                let (sub_dst, sub_rep) = reconstruct_inner(
                    src_schema,
                    src_ptr_size,
                    src_le,
                    &sf.type_name,
                    sub_src,
                    dst_schema,
                    dst_ptr_size,
                    dst_le,
                    &df.type_name,
                    depth + 1,
                )?;
                let dst_slice = dst
                    .get_mut(df.offset + i * dn.size..df.offset + (i + 1) * dn.size)
                    .ok_or_else(|| AetherError::ParseError("SDNA nested target out of bounds".into()))?;
                dst_slice.copy_from_slice(&sub_dst);
                rep.copied_fields += sub_rep.copied_fields;
                rep.widened_fields += sub_rep.widened_fields;
                rep.narrowed_fields += sub_rep.narrowed_fields;
                rep.zeroed_added_fields += sub_rep.zeroed_added_fields;
                rep.dropped_removed_fields += sub_rep.dropped_removed_fields;
                rep.converted_pointers += sub_rep.converted_pointers;
            }
        }
    }

    for sf in &src_s.fields {
        if !matched_src.contains(&sf.field_name) {
            rep.dropped_removed_fields += 1;
        }
    }
    Ok((dst, rep))
}

/// Reconstruct a source struct record into a target SDNA schema, handling added/removed/reordered
/// fields, 32<->64-bit pointers, LE<->BE endianness swaps, char-array resizing (e.g. `ID.name[66]`
/// -> `ID.name[258]`), nested structs, and safe scalar conversions.
pub fn reconstruct_struct(
    src_schema: &SdnaSchema,
    src_ptr_size: u8,
    src_le: bool,
    src_struct_name: &str,
    src_bytes: &[u8],
    dst_schema: &SdnaSchema,
    dst_ptr_size: u8,
    dst_le: bool,
    dst_struct_name: &str,
) -> Result<(Vec<u8>, ReconstructReport), AetherError> {
    reconstruct_inner(
        src_schema,
        src_ptr_size,
        src_le,
        src_struct_name,
        src_bytes,
        dst_schema,
        dst_ptr_size,
        dst_le,
        dst_struct_name,
        0,
    )
}

fn push_u16(out: &mut Vec<u8>, v: u16, le: bool) {
    out.extend_from_slice(&(if le { v.to_le_bytes() } else { v.to_be_bytes() }));
}
fn push_i32(out: &mut Vec<u8>, v: i32, le: bool) {
    out.extend_from_slice(&(if le { v.to_le_bytes() } else { v.to_be_bytes() }));
}
fn push_u32(out: &mut Vec<u8>, v: u32, le: bool) {
    out.extend_from_slice(&(if le { v.to_le_bytes() } else { v.to_be_bytes() }));
}
fn push_u64(out: &mut Vec<u8>, v: u64, le: bool) {
    out.extend_from_slice(&(if le { v.to_le_bytes() } else { v.to_be_bytes() }));
}

/// Encode an `SdnaSchema` into binary `DNA1` (`SDNA`/`NAME`/`TYPE`/`TLEN`/`STRC`) bytes
/// with the requested endianness.
pub fn encode_sdna(schema: &SdnaSchema, le: bool) -> Result<Vec<u8>, AetherError> {
    if schema.types.len() != schema.type_lens.len() {
        return Err(AetherError::InvalidInput("SDNA types/type_lens length mismatch".into()));
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"SDNA");
    out.extend_from_slice(b"NAME");
    push_i32(&mut out, schema.names.len() as i32, le);
    for n in &schema.names {
        out.extend_from_slice(n.as_bytes());
        out.push(0);
    }
    while out.len() % 4 != 0 {
        out.push(0);
    }
    out.extend_from_slice(b"TYPE");
    push_i32(&mut out, schema.types.len() as i32, le);
    for t in &schema.types {
        out.extend_from_slice(t.as_bytes());
        out.push(0);
    }
    while out.len() % 4 != 0 {
        out.push(0);
    }
    out.extend_from_slice(b"TLEN");
    for &tl in &schema.type_lens {
        push_u16(&mut out, tl, le);
    }
    while out.len() % 4 != 0 {
        out.push(0);
    }
    out.extend_from_slice(b"STRC");
    push_i32(&mut out, schema.structs.len() as i32, le);
    for s in &schema.structs {
        let ti = schema
            .types
            .iter()
            .position(|t| t == &s.name)
            .ok_or_else(|| AetherError::InvalidInput(format!("SDNA struct '{}' missing from TYPE", s.name)))?;
        push_u16(&mut out, ti as u16, le);
        push_u16(&mut out, s.fields.len() as u16, le);
        for f in &s.fields {
            let fti = schema
                .types
                .iter()
                .position(|t| t == &f.type_name)
                .ok_or_else(|| AetherError::InvalidInput(format!("SDNA field type '{}' missing", f.type_name)))?;
            let fni = schema
                .names
                .iter()
                .position(|n| n == &f.raw_name)
                .ok_or_else(|| AetherError::InvalidInput(format!("SDNA field name '{}' missing", f.raw_name)))?;
            push_u16(&mut out, fti as u16, le);
            push_u16(&mut out, fni as u16, le);
        }
    }
    Ok(out)
}

/// Build a valid legacy 12-byte `.blend` binary (`BLENDER_vXXX` / `BLENDER_VXXX` / `BLENDER-vXXX` / `BLENDER-VXXX`)
/// for round-trip testing of 32-bit, 64-bit, big-endian, and evolved `DNA1` readers.
pub fn build_legacy_blend(
    pointer_size: u8,
    little_endian: bool,
    file_version: u32,
    sdna: &SdnaSchema,
    blocks: &[(&str, i32, u64, i64, &[u8])],
) -> Result<Vec<u8>, AetherError> {
    if !matches!(pointer_size, 4 | 8) || file_version > 999 {
        return Err(AetherError::InvalidInput("invalid legacy blend header params".into()));
    }
    let mut out = Vec::new();
    out.extend_from_slice(b"BLENDER");
    out.push(if pointer_size == 4 { b'_' } else { b'-' });
    out.push(if little_endian { b'v' } else { b'V' });
    out.extend_from_slice(format!("{file_version:03}").as_bytes());

    let push_bhead = |out: &mut Vec<u8>, code: &str, len: usize, old: u64, sdna_nr: i32, nr: i64| {
        let mut c = [0u8; 4];
        let b = code.as_bytes();
        c[..b.len().min(4)].copy_from_slice(&b[..b.len().min(4)]);
        out.extend_from_slice(&c);
        push_i32(out, len as i32, little_endian);
        if pointer_size == 4 {
            push_u32(out, old as u32, little_endian);
        } else {
            push_u64(out, old, little_endian);
        }
        push_i32(out, sdna_nr, little_endian);
        push_i32(out, nr as i32, little_endian);
    };

    for &(code, sdna_nr, old, nr, payload) in blocks {
        push_bhead(&mut out, code, payload.len(), old, sdna_nr, nr);
        out.extend_from_slice(payload);
    }
    let dna = encode_sdna(sdna, little_endian)?;
    push_bhead(&mut out, "DNA1", dna.len(), 0, 0, 1);
    out.extend_from_slice(&dna);
    push_bhead(&mut out, "ENDB", 0, 0, 0, 0);
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse_sdna, BlendFile};

    fn make_schema(raw: &[(&str, u16, &[(&str, &str)])], ptr_size: usize) -> SdnaSchema {
        let mut names = Vec::<String>::new();
        let mut types: Vec<String> = vec!["char".into(), "short".into(), "int".into(), "float".into(), "double".into(), "void".into()];
        let mut type_lens = vec![1u16, 2, 4, 4, 8, 0];
        for &(sname, slen, fields) in raw {
            if !types.iter().any(|t| t == sname) {
                types.push(sname.into());
                type_lens.push(slen);
            }
            for &(_, rn) in fields {
                if !names.iter().any(|n: &String| n == rn) {
                    names.push(rn.into());
                }
            }
        }
        let mut buf = Vec::new();
        buf.extend_from_slice(b"SDNA");
        buf.extend_from_slice(b"NAME");
        push_i32(&mut buf, names.len() as i32, true);
        for n in &names { buf.extend_from_slice(n.as_bytes()); buf.push(0); }
        while buf.len() % 4 != 0 { buf.push(0); }
        buf.extend_from_slice(b"TYPE");
        push_i32(&mut buf, types.len() as i32, true);
        for t in &types { buf.extend_from_slice(t.as_bytes()); buf.push(0); }
        while buf.len() % 4 != 0 { buf.push(0); }
        buf.extend_from_slice(b"TLEN");
        for &l in &type_lens { push_u16(&mut buf, l, true); }
        while buf.len() % 4 != 0 { buf.push(0); }
        buf.extend_from_slice(b"STRC");
        push_i32(&mut buf, raw.len() as i32, true);
        for &(sname, _, fields) in raw {
            let ti = types.iter().position(|t| t == sname).unwrap() as u16;
            push_u16(&mut buf, ti, true);
            push_u16(&mut buf, fields.len() as u16, true);
            for &(ft, rn) in fields {
                let fti = types.iter().position(|t| t == ft).unwrap() as u16;
                let fni = names.iter().position(|n| n == rn).unwrap() as u16;
                push_u16(&mut buf, fti, true);
                push_u16(&mut buf, fni, true);
            }
        }
        parse_sdna(&buf, ptr_size, true).unwrap()
    }

    #[test]
    fn reconstructs_32bit_be_evolved_struct_into_64bit_le() {
        let src_schema = make_schema(&[(
            "Node",
            4 + 4 + 2 + 4 + 8, // next(4) + legacy(4) + count(2) + weight(4) + name[8]
            &[("void", "*next"), ("int", "legacy"), ("short", "count"), ("float", "weight"), ("char", "name[8]")],
        )], 4);
        let dst_schema = make_schema(&[(
            "Node",
            16 + 8 + 4 + 8 + 4, // name[16] + weight(8) + count(4) + next(8) + added(4)
            &[("char", "name[16]"), ("double", "weight"), ("int", "count"), ("void", "*next"), ("int", "added")],
        )], 8);

        let mut src = Vec::new();
        src.extend_from_slice(&0x1234_5678u32.to_be_bytes()); // *next
        src.extend_from_slice(&99i32.to_be_bytes()); // legacy (dropped)
        src.extend_from_slice(&(-7i16).to_be_bytes()); // count (widened to int)
        src.extend_from_slice(&3.5f32.to_be_bytes()); // weight (widened to double)
        src.extend_from_slice(b"OBCube\0\0"); // name[8] -> name[16]

        let (dst, rep) = reconstruct_struct(&src_schema, 4, false, "Node", &src, &dst_schema, 8, true, "Node").unwrap();
        assert_eq!(rep.zeroed_added_fields, 1);
        assert_eq!(rep.dropped_removed_fields, 1);
        assert_eq!(rep.converted_pointers, 1);
        assert_eq!(rep.widened_fields, 3); // name, weight, count
        assert_eq!(&dst[0..8], b"OBCube\0\0");
        assert_eq!(&dst[8..16], &[0u8; 8]);
        assert_eq!(f64::from_le_bytes(dst[16..24].try_into().unwrap()), 3.5);
        assert_eq!(i32::from_le_bytes(dst[24..28].try_into().unwrap()), -7);
        assert_eq!(u64::from_le_bytes(dst[28..36].try_into().unwrap()), 0x1234_5678);
        assert_eq!(i32::from_le_bytes(dst[36..40].try_into().unwrap()), 0);
    }

    #[test]
    fn rejects_64_to_32_pointer_truncation_and_long_id_name() {
        let s64 = make_schema(&[("Ptr", 8, &[("void", "*p")])], 8);
        let s32 = make_schema(&[("Ptr", 4, &[("void", "*p")])], 4);
        let big = 0x1_0000_0005u64.to_le_bytes();
        assert!(reconstruct_struct(&s64, 8, true, "Ptr", &big, &s32, 4, true, "Ptr").is_err());

        // Blender 5.x ID.name[258] (> 66 chars) round-trips cleanly through BlendFile::extract_objects
        let long_name = format!("OB{}", "LongName_".repeat(12)); // 110 chars
        let schema = make_schema(&[
            ("ID", 258, &[("char", "name[258]")]),
            ("Object", 258 + 2 + 8 + 12 + 12 + 12, &[
                ("ID", "id"), ("short", "type"), ("void", "*data"),
                ("float", "loc[3]"), ("float", "rot[3]"), ("float", "scale[3]"),
            ]),
        ], 8);
        let mut ob = vec![0u8; 258 + 2 + 8 + 36];
        ob[..long_name.len()].copy_from_slice(long_name.as_bytes());
        ob[258..260].copy_from_slice(&1i16.to_le_bytes());
        let bytes = build_legacy_blend(8, true, 502, &schema, &[("OB", 1, 0x1000, 1, &ob)]).unwrap();
        let bf = BlendFile::from_bytes(&bytes).unwrap();
        assert_eq!(bf.extract_objects()[0].name, &long_name[2..]);
    }

    #[test]
    fn parses_32bit_big_endian_blend_file_end_to_end() {
        let schema = make_schema(&[
            ("ID", 66, &[("char", "name[66]")]),
            ("Object", 66 + 2 + 4 + 12 + 12 + 12, &[
                ("ID", "id"), ("short", "type"), ("void", "*data"),
                ("float", "loc[3]"), ("float", "rot[3]"), ("float", "scale[3]"),
            ]),
        ], 4);
        let mut ob = vec![0u8; 66 + 2 + 4 + 36];
        ob[..8].copy_from_slice(b"OBLegacy");
        ob[66..68].copy_from_slice(&1i16.to_be_bytes());
        ob[68..72].copy_from_slice(&0x0000_2000u32.to_be_bytes());
        ob[72..76].copy_from_slice(&2.5f32.to_be_bytes());
        ob[96..100].copy_from_slice(&1.0f32.to_be_bytes());
        ob[100..104].copy_from_slice(&1.0f32.to_be_bytes());
        ob[104..108].copy_from_slice(&1.0f32.to_be_bytes());
        let bytes = build_legacy_blend(4, false, 279, &schema, &[("OB", 1, 0x1234, 1, &ob)]).unwrap();
        let bf = BlendFile::from_bytes(&bytes).unwrap();
        assert_eq!(bf.header.pointer_size, 4);
        assert!(!bf.header.little_endian);
        let objs = bf.extract_objects();
        assert_eq!(objs.len(), 1);
        assert_eq!(objs[0].name, "Legacy");
        assert_eq!(objs[0].data_ptr, 0x2000);
        assert_eq!(objs[0].transform.location[0], 2.5);
    }

    #[test]
    fn rejects_malformed_non_aligned_sdna_without_panic() {
        let bad = b"SDNANAME\x01\x00\x00\x00a"; // len=13, unaligned after NUL wait no NUL
        assert!(parse_sdna(bad, 8, true).is_err());
        let bad2 = b"SDNANAME\x01\x00\x00\x00a\x00"; // len=14, aligned cursor jumps to 16 > 14
        assert!(parse_sdna(bad2, 8, true).is_err());
    }
}
