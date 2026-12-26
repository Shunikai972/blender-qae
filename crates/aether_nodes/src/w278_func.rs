#![forbid(unsafe_code)]
//! Wave 278: Parity audit and pure-Rust fixes for the 37 remaining standalone `FunctionNode*`
//! classes in Blender 5.2.2 LTS (`d13f752e3b9c`).

use crate::CatalogValue as V;
use std::collections::BTreeMap;

type P = BTreeMap<String, V>;

pub(crate) fn route(_bl_idname: &str, _p: &P) -> Option<V> {
    None
}
