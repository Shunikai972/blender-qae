//! USDC 0.8 authored variant selections and reference list operations.
//! No filesystem access. Unresolved asset references are returned to the caller.
use super::usdc::*;
use aether_core::AetherError;
use std::collections::BTreeMap;
use std::io::Read;

#[path="codex_rigs/usdc_scalar_comp.rs"]
pub mod scalar;

#[derive(Debug)]
pub struct Reference {
    pub owner: String,
    pub asset: String,
    pub target: String,
    pub offset: f64,
    pub scale: f64,
    pub operation: &'static str,
}

#[derive(Debug, Clone, PartialEq)]
pub enum UsdcDictValue {
    Bool(bool),
    Int(i64),
    UInt(u64),
    Float(f32),
    Double(f64),
    String(String),
    Dict(BTreeMap<String, UsdcDictValue>),
    Raw { type_id: u8 },
}

#[derive(Default, Debug)]
pub struct Composition {
    /// Root-layer metadata for references with no authored prim path.
    pub default_prim:Option<String>,
    pub selections: BTreeMap<(String, String), String>,
    pub sub_layers: Vec<String>,
    pub references: Vec<Reference>,
    pub payloads: Vec<Reference>,
    pub custom_dicts: Vec<(String, usize)>,
    pub decoded_dicts: BTreeMap<String, BTreeMap<String, UsdcDictValue>>,
    pub unresolved_assets: Vec<String>,
    /// Typed prim paths after variant selection, subLayers, references, and payloads.
    pub prim_types: BTreeMap<String, String>,
}

fn decode_dict_value(
    data: &[u8],
    rep: u64,
    tokens: &[String],
    strings: &[&String],
    depth: usize,
) -> Result<UsdcDictValue, AetherError> {
    if depth > 8 {
        return Err(invalid());
    }
    let tid = ((rep >> 48) & 0xFF) as u8;
    let inl = rep & REP_INLINE_BIT != 0;
    let pay = (rep & REP_PAYLOAD_MASK) as usize;
    match tid {
        1 if inl => Ok(UsdcDictValue::Bool(pay != 0)),
        3 if inl => Ok(UsdcDictValue::Int(pay as u32 as i32 as i64)),
        4 if inl => Ok(UsdcDictValue::UInt(pay as u32 as u64)),
        5 if inl => Ok(UsdcDictValue::Int(pay as i32 as i64)),
        6 if inl => Ok(UsdcDictValue::UInt(pay as u64)),
        8 if inl => Ok(UsdcDictValue::Float(f32::from_bits(pay as u32))),
        9 if inl => Ok(UsdcDictValue::Double(f64::from(f32::from_bits(pay as u32)))),
        9 => {
            let mut r = data.get(pay..).ok_or_else(invalid)?;
            Ok(UsdcDictValue::Double(f64::from_le_bytes(read(&mut r)?)))
        }
        10 if inl => Ok(UsdcDictValue::String(
            strings.get(pay).map(|s| (*s).clone()).unwrap_or_default(),
        )),
        11 if inl => Ok(UsdcDictValue::String(
            tokens.get(pay).cloned().unwrap_or_default(),
        )),
        12 | 13 if inl => Ok(UsdcDictValue::String(
            strings.get(pay).map(|s| (*s).clone()).unwrap_or_default(),
        )),
        31 if !inl => {
            let mut r = data.get(pay..).ok_or_else(invalid)?;
            Ok(UsdcDictValue::Dict(decode_vt_dict(data, &mut r, tokens, strings, depth + 1)?))
        }
        _ => Ok(UsdcDictValue::Raw { type_id: tid }),
    }
}

fn decode_vt_dict_entries<'a>(
    data: &'a [u8],
    r: &mut &'a [u8],
    n: usize,
    tokens: &[String],
    strings: &[&String],
    depth: usize,
) -> Result<BTreeMap<String, UsdcDictValue>, AetherError> {
    let mut map = BTreeMap::new();
    for _ in 0..n {
        let key_idx = index(r)?;
        let key = (*strings.get(key_idx).ok_or_else(invalid)?).clone();
        // Sdf_CrateFile VtDictionary entry: string_idx (u32), rel_off (i64) from its own position
        // to the trailing ValueRep (u64); out-of-line payloads sit between rel_off and ValueRep.
        let rel_pos = data.len().saturating_sub(r.len());
        let rel = i64::from_le_bytes(read(r)?);
        let voff = (rel_pos as i64)
            .checked_add(rel)
            .and_then(|x| usize::try_from(x).ok())
            .ok_or_else(invalid)?;
        let vb = data.get(voff..voff + 8).ok_or_else(invalid)?;
        let vrep = u64::from_le_bytes(vb.try_into().unwrap());
        map.insert(key, decode_dict_value(data, vrep, tokens, strings, depth)?);
        if voff >= rel_pos + 8 {
            *r = data.get(voff + 8..).ok_or_else(invalid)?;
        }
    }
    Ok(map)
}

fn decode_vt_dict<'a>(
    data: &'a [u8],
    r: &mut &'a [u8],
    tokens: &[String],
    strings: &[&String],
    depth: usize,
) -> Result<BTreeMap<String, UsdcDictValue>, AetherError> {
    let n = count(r)?;
    decode_vt_dict_entries(data, r, n, tokens, strings, depth)
}

fn invalid() -> AetherError {
    AetherError::ParseError("Invalid or unsupported USDC composition".into())
}
fn read<const N: usize>(r: &mut &[u8]) -> Result<[u8; N], AetherError> {
    let mut b = [0; N];
    r.read_exact(&mut b).map_err(|_| invalid())?;
    Ok(b)
}
fn index(r: &mut &[u8]) -> Result<usize, AetherError> {
    Ok(u32::from_le_bytes(read(r)?) as usize)
}
fn count(r: &mut &[u8]) -> Result<usize, AetherError> {
    let n = u64::from_le_bytes(read(r)?) as usize;
    if n > r.len() / 4 {
        return Err(invalid());
    }
    Ok(n)
}

pub fn import_usdc_composition(data: &[u8]) -> Result<Composition, AetherError> {
    let h = parse_usdc_header(data)?;
    let tokens = decode_tokens(data, &h)?;
    let fields = decode_fields(data, &h)?;
    let sets = decode_fieldsets(data, &h)?;
    let paths = decode_paths(data, &h, &tokens)?;
    let specs = decode_specs(data, &h)?;
    let (_, start, len) = h
        .sections
        .iter()
        .find(|s| s.0 == "STRINGS")
        .ok_or_else(invalid)?;
    let mut r = data
        .get(*start as usize..)
        .and_then(|b| b.get(..*len as usize))
        .ok_or_else(invalid)?;
    let mut strings = Vec::new();
    for _ in 0..count(&mut r)? {
        strings.push(tokens.get(index(&mut r)?).ok_or_else(invalid)?)
    }
    let string = |r: &mut &[u8]| -> Result<String, AetherError> {
        Ok((*strings.get(index(r)?).ok_or_else(invalid)?).clone())
    };
    let mut out = Composition::default();
    let mut types = Vec::new();
    for (pid, fs, _) in specs {
        let path = paths.get(pid).ok_or_else(invalid)?;
        for &fi in sets
            .get(fs..)
            .ok_or_else(invalid)?
            .iter()
            .take_while(|i| **i >= 0)
        {
            let &(tok, v) = fields.get(fi as usize).ok_or_else(invalid)?;
            let field = tokens.get(tok).ok_or_else(invalid)?;
            let payload = (v & REP_PAYLOAD_MASK) as usize;
            match field.as_str() {
                "defaultPrim" if path == "/" && v & REP_INLINE_BIT!=0 => {
                    let token=tokens.get(payload).ok_or_else(invalid)?;
                    if !token.is_empty(){out.default_prim=Some(token.clone());}
                }
                "typeName" if !path.contains('.') && v & REP_INLINE_BIT != 0 => {
                    types.push((path, tokens.get(payload).ok_or_else(invalid)?));
                }
                "variantSelection" => {
                    let mut r = data.get(payload..).ok_or_else(invalid)?;
                    for _ in 0..count(&mut r)? {
                        out.selections
                            .insert((path.clone(), string(&mut r)?), string(&mut r)?);
                    }
                }
                "subLayers" => {
                    let mut r = data.get(payload..).ok_or_else(invalid)?;
                    let n = count(&mut r)?;
                    for _ in 0..n {
                        if let Ok(s) = string(&mut r) {
                            if !s.is_empty() {
                                out.sub_layers.push(s);
                            }
                        }
                    }
                }
                "references" | "payload" | "payloads" => {
                    let is_payload = field.as_str() != "references";
                    let mut r = data.get(payload..).ok_or_else(invalid)?;
                    let flags = read::<1>(&mut r)?[0];
                    if flags & 128 != 0 {
                        return Err(invalid());
                    }
                    for (bit, operation) in [
                        (2, "explicit"),
                        (4, "add"),
                        (32, "prepend"),
                        (64, "append"),
                        (8, "delete"),
                        (16, "order"),
                    ] {
                        if flags & bit == 0 {
                            continue;
                        }
                        for _ in 0..count(&mut r)? {
                            let asset = string(&mut r)?;
                            let target = paths.get(index(&mut r)?).ok_or_else(invalid)?.clone();
                            let offset = f64::from_le_bytes(read(&mut r)?);
                            let scale = f64::from_le_bytes(read(&mut r)?);
                            // OpenUSD SdfPayload omits the trailing customData VtDictionary present on SdfReference.
                            if !is_payload {
                                let dict_n = count(&mut r)?;
                                if dict_n > 0 {
                                    let dmap = decode_vt_dict_entries(data, &mut r, dict_n, &tokens, &strings, 1)?;
                                    out.custom_dicts.push((format!("{path}:{field}"), dict_n));
                                    out.decoded_dicts.insert(format!("{path}:{field}"), dmap);
                                }
                            }
                            let rec = Reference {
                                owner: path.clone(),
                                asset,
                                target,
                                scale,
                                offset,
                                operation,
                            };
                            if is_payload {
                                out.payloads.push(rec);
                            } else {
                                out.references.push(rec);
                            }
                        }
                    }
                }
                "customData" => {
                    if v & REP_INLINE_BIT == 0 {
                        let mut dr = data.get(payload..).ok_or_else(invalid)?;
                        let dmap = decode_vt_dict(data, &mut dr, &tokens, &strings, 1)?;
                        out.custom_dicts.push((format!("{path}:customData"), dmap.len()));
                        out.decoded_dicts.insert(format!("{path}:customData"), dmap);
                    }
                }
                _ => {}
            }
        }
    }
    'prim: for (path, ty) in types {
        let mut active = String::new();
        for part in path.split('/').filter(|p| !p.is_empty()) {
            if let Some(v) = part.strip_prefix('{').and_then(|p| p.strip_suffix('}')) {
                let (name, value) = v.split_once('=').ok_or_else(invalid)?;
                if out
                    .selections
                    .get(&(active.clone(), name.into()))
                    .map(String::as_str)
                    != Some(value)
                {
                    continue 'prim;
                }
            } else {
                active.push('/');
                active.push_str(part);
            }
        }
        out.prim_types.insert(active, ty.clone());
    }
    let local = out.prim_types.clone();
    for link in out.references.iter().chain(out.payloads.iter()) {
        if !link.asset.is_empty()
            || !matches!(link.operation, "explicit" | "add" | "prepend" | "append")
            || link.target.is_empty()
        {
            if !link.asset.is_empty() {
                out.unresolved_assets.push(link.asset.clone());
            }
            continue;
        }
        for (path, ty) in &local {
            if let Some(suffix) = path.strip_prefix(&link.target) {
                if suffix.is_empty() || suffix.starts_with('/') {
                    out.prim_types
                        .entry(format!("{}{suffix}", link.owner))
                        .or_insert_with(|| ty.clone());
                }
            }
        }
    }
    Ok(out)
}

/// Recursively resolve nested USDC `subLayers`, external `references`, and `payloads`
/// through a caller-supplied byte resolver (zero ambient filesystem access, cycle-safe, depth-bounded).
pub fn resolve_usdc_composition(
    root_bytes: &[u8],
    resolver: &dyn Fn(&str) -> Option<Vec<u8>>,
    max_depth: usize,
) -> Result<Composition, AetherError> {
    fn recurse(
        bytes: &[u8],
        resolver: &dyn Fn(&str) -> Option<Vec<u8>>,
        depth: usize,
        visited: &mut std::collections::BTreeSet<String>,
    ) -> Result<Composition, AetherError> {
        let mut comp = import_usdc_composition(bytes)?;
        if depth == 0 {
            comp.unresolved_assets.extend(comp.sub_layers.iter().cloned());
            comp.unresolved_assets.sort(); comp.unresolved_assets.dedup();
            return Ok(comp);
        }
        comp.unresolved_assets.clear();
        // Local opinions already won. Insert-if-absent requires strong-to-weak source order.
        for layer in comp.sub_layers.clone() {
            if !visited.insert(layer.clone()) {
                comp.unresolved_assets.push(layer.clone()); continue;
            }
            match resolver(&layer) {
                Some(sub_bytes) => {
                    let sub = recurse(&sub_bytes, resolver, depth - 1, visited)?;
                    for (k, v) in sub.prim_types {
                        comp.prim_types.entry(k).or_insert(v);
                    }
                    comp.unresolved_assets.extend(sub.unresolved_assets);
                }
                None => comp.unresolved_assets.push(layer.clone()),
            }
            visited.remove(&layer);
        }
        let external: Vec<(String, String, String)> = comp
            .references
            .iter()
            .chain(comp.payloads.iter())
            .filter(|l| !l.asset.is_empty() && matches!(l.operation, "explicit" | "add" | "prepend" | "append"))
            .map(|l| (l.asset.clone(), l.owner.clone(), l.target.clone()))
            .collect();
        for (asset, owner, target) in external {
            if !visited.insert(asset.clone()) {
                comp.unresolved_assets.push(asset.clone()); continue;
            }
            match resolver(&asset) {
                Some(ref_bytes) => {
                    let sub = recurse(&ref_bytes, resolver, depth - 1, visited)?;
                    let src_root = if target.is_empty() {
                        match &sub.default_prim {
                            Some(p)=>format!("/{}",p.trim_start_matches('/')),
                            None=>{comp.unresolved_assets.push(asset.clone());visited.remove(&asset);continue;}
                        }
                    } else {target};
                    for (p, ty) in sub.prim_types {
                        let mapped = if src_root == "/" {
                            format!("{owner}{p}")
                        } else if let Some(suf) = p.strip_prefix(&src_root) {
                            if suf.is_empty() || suf.starts_with('/') {
                                format!("{owner}{suf}")
                            } else {
                                continue;
                            }
                        } else {
                            continue;
                        };
                        comp.prim_types.entry(mapped).or_insert(ty);
                    }
                    comp.unresolved_assets.extend(sub.unresolved_assets);
                }
                None => comp.unresolved_assets.push(asset.clone()),
            }
            visited.remove(&asset);
        }
        Ok(comp)
    }
    let mut visited = std::collections::BTreeSet::new();
    recurse(root_bytes, resolver, max_depth.min(8), &mut visited)
}
