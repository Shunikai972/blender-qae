"""Generate pure-Rust `crates/aether_rna/src/generated_props.rs` containing typed RNA
property schemas (type, readonly, min, max, default, enum_items) for 42 core Blender 5.2.2 LTS
structs (1,714 properties) extracted directly from `mapping/rna_core_properties.json`.
"""

from __future__ import annotations

import json
import math
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
IN_PATH = ROOT / "mapping" / "rna_core_properties.json"
OUT_RS = ROOT / "crates" / "aether_rna" / "src" / "generated_props.rs"


def esc(s: str) -> str:
    return (s or "").replace("\\", "\\\\").replace('"', '\\"').replace("\r", " ").replace("\n", " ")


def fmt_opt_f64(val) -> str:
    if val is None or not isinstance(val, (int, float)) or not math.isfinite(val):
        return "None"
    return f"Some({float(val)!r})"


def main() -> None:
    data = json.loads(IN_PATH.read_text(encoding="utf-8"))
    lines = [
        "//! Auto-generated from real Blender 5.2.2 LTS `bl_rna.properties`.",
        "//! Source: `mapping/rna_core_properties.json` (do not edit manually).",
        "",
        "#[derive(Debug, Clone, Copy, serde::Serialize)]",
        "pub struct RnaPropInfo {",
        "    pub struct_id: &'static str,",
        "    pub id: &'static str,",
        "    pub prop_type: &'static str,",
        "    pub readonly: bool,",
        "    pub min: Option<f64>,",
        "    pub max: Option<f64>,",
        "    pub default_num: Option<f64>,",
        "    pub default_bool: Option<bool>,",
        "    pub enum_items: &'static [&'static str],",
        "}",
        "",
        "pub static RNA_CORE_PROPS: &[RnaPropInfo] = &[",
    ]
    total = 0
    for s_id, props in data["structs"].items():
        for p in props:
            db = p.get("default_bool")
            db_expr = "None" if db is None else ("Some(true)" if db else "Some(false)")
            enums = p.get("enum_items") or []
            enum_expr = "&[" + ", ".join(f'"{esc(e)}"' for e in enums) + "]"
            lines.append(
                f'    RnaPropInfo {{ struct_id: "{esc(s_id)}", id: "{esc(p["id"])}", '
                f'prop_type: "{esc(p["type"])}", readonly: {"true" if p.get("readonly") else "false"}, '
                f'min: {fmt_opt_f64(p.get("min"))}, max: {fmt_opt_f64(p.get("max"))}, '
                f'default_num: {fmt_opt_f64(p.get("default"))}, default_bool: {db_expr}, '
                f'enum_items: {enum_expr} }},'
            )
            total += 1
    lines.append("];")
    lines.append("")
    OUT_RS.write_text("\n".join(lines), encoding="utf-8")
    print(f"Generated {OUT_RS}: {total} typed RNA properties across {len(data['structs'])} core structs")


if __name__ == "__main__":
    main()
