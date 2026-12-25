"""Generate pure-Rust `aether_rna` registry of all Blender 5.2.2 LTS RNA structs
from `mapping/blender_runtime_introspection.json` (4,012 structs, inheritance, property/function counts).
Zero empty stubs: produces a real searchable, inheritance-aware runtime registry.
"""

from __future__ import annotations

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
IN_PATH = ROOT / "mapping" / "blender_runtime_introspection.json"
OUT_RS = ROOT / "crates" / "aether_rna" / "src" / "generated_structs.rs"


def esc(s: str) -> str:
    return (s or "").replace("\\", "\\\\").replace('"', '\\"').replace("\r", " ").replace("\n", " ")[:180]


def main() -> None:
    data = json.loads(IN_PATH.read_text(encoding="utf-8"))
    structs = data["rna_structs"]
    OUT_RS.parent.mkdir(parents=True, exist_ok=True)

    lines = [
        "//! Auto-generated from Blender 5.2.2 LTS runtime RNA introspection.",
        "//! Source: `mapping/blender_runtime_introspection.json` (do not edit manually).",
        "",
        "use crate::RnaStructInfo;",
        "",
        f"pub const BLENDER_RNA_VERSION: &str = \"{esc(data['blender_version_string'])}\";",
        "",
        "pub static RNA_STRUCTS: &[RnaStructInfo] = &[",
    ]
    for s in structs:
        base = s.get("base") or ""
        base_expr = f"Some(\"{esc(base)}\")" if base else "None"
        lines.append(
            f"    RnaStructInfo {{ identifier: \"{esc(s['identifier'])}\", "
            f"name: \"{esc(s.get('name') or s['identifier'])}\", "
            f"base: {base_expr}, "
            f"property_count: {int(s.get('property_count', 0))}, "
            f"function_count: {int(s.get('function_count', 0))}, "
            f"description: \"{esc(s.get('description') or '')}\" }},"
        )
    lines.append("];")
    lines.append("")
    OUT_RS.write_text("\n".join(lines), encoding="utf-8")
    print(f"Generated {OUT_RS}: {len(structs)} RNA structs")


if __name__ == "__main__":
    main()
