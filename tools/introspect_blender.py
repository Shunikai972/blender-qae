"""Introspect a real Blender executable (--background --factory-startup --python).

Extracts exact runtime registries (operators, modifiers, nodes, RNA structs,
import/export handlers, build info, defaults) into JSON for AETHER mapping.
"""

from __future__ import annotations

import json
import os
import sys
from pathlib import Path

import bpy


def safe_str(val) -> str:
    try:
        return str(val)
    except Exception:
        return ""


def get_output_path() -> Path:
    argv = sys.argv
    if "--" in argv:
        rest = argv[argv.index("--") + 1 :]
        if rest:
            return Path(rest[0])
    return Path("mapping/blender_runtime_introspection.json")


def collect_operators() -> list[dict]:
    ops = []
    for mod_name in sorted(dir(bpy.ops)):
        if mod_name.startswith("_"):
            continue
        mod = getattr(bpy.ops, mod_name, None)
        if mod is None:
            continue
        for op_name in sorted(dir(mod)):
            if op_name.startswith("_"):
                continue
            op_func = getattr(mod, op_name, None)
            if op_func is None:
                continue
            try:
                rna = op_func.get_rna_type()
            except Exception:
                continue
            props = []
            for prop in rna.properties:
                if prop.identifier == "rna_type":
                    continue
                entry = {
                    "identifier": prop.identifier,
                    "name": prop.name,
                    "type": prop.type,
                    "subtype": getattr(prop, "subtype", "NONE"),
                    "description": prop.description,
                }
                try:
                    if hasattr(prop, "default"):
                        d = prop.default
                        if isinstance(d, (bool, int, float, str)):
                            entry["default"] = d
                        else:
                            entry["default"] = repr(d)
                    elif hasattr(prop, "default_array"):
                        entry["default"] = list(prop.default_array)
                except Exception:
                    pass
                try:
                    if prop.type == "ENUM":
                        entry["enum_items"] = [it.identifier for it in prop.enum_items]
                except Exception:
                    pass
                props.append(entry)

            bl_options = []
            try:
                # Look up corresponding Operator class in bpy.types if registered
                cls_id = rna.identifier
                op_cls = getattr(bpy.types, cls_id, None)
                if op_cls is not None and hasattr(op_cls, "bl_options"):
                    bl_options = sorted(list(op_cls.bl_options))
            except Exception:
                pass

            ops.append(
                {
                    "idname": f"{mod_name}.{op_name}",
                    "module": mod_name,
                    "name": op_name,
                    "rna_identifier": rna.identifier,
                    "label": rna.name,
                    "description": rna.description,
                    "bl_options": bl_options,
                    "properties": props,
                }
            )
    return ops


def collect_modifiers() -> list[dict]:
    mods = []
    mod_base = bpy.types.Modifier.bl_rna
    type_prop = mod_base.properties["type"]
    enum_items = {it.identifier: it for it in type_prop.enum_items}

    # Map Modifier.type identifier -> RNA struct name
    struct_by_type = {}
    for cls_name in dir(bpy.types):
        cls = getattr(bpy.types, cls_name, None)
        if cls is None or not hasattr(cls, "bl_rna"):
            continue
        rna = cls.bl_rna
        base = rna.base
        is_mod = False
        while base is not None:
            if base.identifier == "Modifier":
                is_mod = True
                break
            base = base.base
        if not is_mod or rna.identifier == "Modifier":
            continue
        struct_by_type[rna.identifier] = rna

    for ident, it in enum_items.items():
        # Attempt matching RNA struct
        matched_rna = None
        for rna_id, rna in struct_by_type.items():
            if rna.name.lower() == it.name.lower() or rna_id.upper().replace("MODIFIER", "").strip("_") == ident.replace("_", ""):
                matched_rna = rna
                break
        if matched_rna is None:
            norm = ident.replace("_", "")
            for rna_id, rna in struct_by_type.items():
                if rna_id.upper().replace("MODIFIER", "") == norm:
                    matched_rna = rna
                    break

        props = []
        if matched_rna is not None:
            for p in matched_rna.properties:
                if p.identifier == "rna_type":
                    continue
                props.append(
                    {
                        "identifier": p.identifier,
                        "name": p.name,
                        "type": p.type,
                        "description": p.description,
                    }
                )
        mods.append(
            {
                "identifier": ident,
                "name": it.name,
                "description": it.description,
                "value": it.value,
                "rna_struct": matched_rna.identifier if matched_rna else None,
                "property_count": len(props),
                "properties": props,
            }
        )
    return mods


def collect_nodes() -> list[dict]:
    node_bases = {
        "GeometryNode": "GEOMETRY",
        "ShaderNode": "SHADER",
        "CompositorNode": "COMPOSITING",
        "TextureNode": "TEXTURE",
        "FunctionNode": "FUNCTION",
        "NodeInternal": "INTERNAL",
    }
    nodes = []
    for cls_name in sorted(dir(bpy.types)):
        cls = getattr(bpy.types, cls_name, None)
        if cls is None or not hasattr(cls, "bl_rna"):
            continue
        rna = cls.bl_rna
        category = None
        base = rna.base
        chain = []
        while base is not None:
            chain.append(base.identifier)
            if base.identifier in node_bases and category is None:
                category = node_bases[base.identifier]
            base = base.base
        if "Node" not in chain:
            continue
        if rna.identifier in node_bases or rna.identifier in ("Node", "NodeInternal"):
            continue
        if category is None:
            category = "GENERAL"

        props = []
        for p in rna.properties:
            if p.identifier in ("rna_type",):
                continue
            props.append({"identifier": p.identifier, "type": p.type, "name": p.name})

        nodes.append(
            {
                "bl_idname": rna.identifier,
                "name": rna.name,
                "category": category,
                "description": rna.description,
                "base": rna.base.identifier if rna.base else None,
                "property_count": len(props),
                "properties": props,
            }
        )
    return nodes


def collect_rna_structs() -> list[dict]:
    structs = []
    for cls_name in sorted(dir(bpy.types)):
        cls = getattr(bpy.types, cls_name, None)
        if cls is None or not hasattr(cls, "bl_rna"):
            continue
        rna = cls.bl_rna
        structs.append(
            {
                "identifier": rna.identifier,
                "name": rna.name,
                "base": rna.base.identifier if rna.base else None,
                "property_count": len(rna.properties),
                "function_count": len(rna.functions),
                "description": rna.description,
            }
        )
    return structs


def collect_io_handlers() -> dict:
    file_handlers = []
    for cls_name in sorted(dir(bpy.types)):
        cls = getattr(bpy.types, cls_name, None)
        if cls is None or not hasattr(cls, "bl_rna"):
            continue
        rna = cls.bl_rna
        base = rna.base
        while base is not None:
            if base.identifier == "FileHandler":
                file_handlers.append(
                    {
                        "identifier": rna.identifier,
                        "label": getattr(cls, "bl_label", rna.name),
                        "file_extensions": getattr(cls, "bl_file_extensions", ""),
                        "import_operator": getattr(cls, "bl_import_operator", ""),
                        "export_operator": getattr(cls, "bl_export_operator", ""),
                    }
                )
                break
            base = base.base
    return {
        "file_handlers": file_handlers,
        "collections": [
            attr for attr in sorted(dir(bpy.data)) if not attr.startswith("_") and isinstance(getattr(bpy.data, attr, None), bpy.types.bpy_prop_collection)
        ],
    }


def main() -> None:
    out_path = get_output_path()
    out_path.parent.mkdir(parents=True, exist_ok=True)

    ops = collect_operators()
    mods = collect_modifiers()
    nodes = collect_nodes()
    structs = collect_rna_structs()
    io = collect_io_handlers()

    scene = bpy.context.scene
    data = {
        "blender_version": list(bpy.app.version),
        "blender_version_string": bpy.app.version_string,
        "build_hash": bpy.app.build_hash.decode("utf-8", "replace") if isinstance(bpy.app.build_hash, bytes) else safe_str(bpy.app.build_hash),
        "build_branch": bpy.app.build_branch.decode("utf-8", "replace") if isinstance(bpy.app.build_branch, bytes) else safe_str(bpy.app.build_branch),
        "build_date": bpy.app.build_date.decode("utf-8", "replace") if isinstance(bpy.app.build_date, bytes) else safe_str(bpy.app.build_date),
        "build_platform": bpy.app.build_platform.decode("utf-8", "replace") if isinstance(bpy.app.build_platform, bytes) else safe_str(bpy.app.build_platform),
        "python_version": sys.version,
        "coordinate_system": {
            "handedness": "right_handed",
            "up_axis": "+Z",
            "forward_axis": "-Y",
            "unit_system": scene.unit_settings.system,
            "scale_length": scene.unit_settings.scale_length,
            "length_unit": scene.unit_settings.length_unit,
        },
        "defaults": {
            "fps": scene.render.fps,
            "frame_start": scene.frame_start,
            "frame_end": scene.frame_end,
            "render_engine": scene.render.engine,
            "resolution_x": scene.render.resolution_x,
            "resolution_y": scene.render.resolution_y,
            "view_transform": scene.view_settings.view_transform,
        },
        "counts": {
            "operators": len(ops),
            "modifiers": len(mods),
            "nodes": len(nodes),
            "rna_structs": len(structs),
            "file_handlers": len(io["file_handlers"]),
            "bpy_data_collections": len(io["collections"]),
        },
        "operators": ops,
        "modifiers": mods,
        "nodes": nodes,
        "rna_structs": structs,
        "io": io,
    }

    with out_path.open("w", encoding="utf-8") as f:
        json.dump(data, f, indent=2, ensure_ascii=False)

    print(
        f"[AETHER introspect] Wrote {out_path} | "
        f"ops={len(ops)} mods={len(mods)} nodes={len(nodes)} rna_structs={len(structs)} "
        f"file_handlers={len(io['file_handlers'])}"
    )


if __name__ == "__main__":
    main()
