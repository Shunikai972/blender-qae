"""Minimal temporary Blender 5.2.2 LTS adapter for AETHER Phase 1.

Strictly typed command interface (NO arbitrary eval/exec).
Registered in docs/PORTING_STRATEGY.md migration register — slated for removal in Phase 9.
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

import bpy
from mathutils import Vector


def export_mesh_data(mesh: bpy.types.Mesh) -> dict:
    verts = [[float(v.co.x), float(v.co.y), float(v.co.z)] for v in mesh.vertices]
    edges = [[int(e.vertices[0]), int(e.vertices[1])] for e in mesh.edges]
    faces = [
        {
            "vertices": [int(vi) for vi in p.vertices],
            "material_index": int(p.material_index),
            "smooth": bool(p.use_smooth),
        }
        for p in mesh.polygons
    ]
    return {
        "name": mesh.name,
        "vertices": verts,
        "edges": edges,
        "faces": faces,
        "vertex_count": len(verts),
        "edge_count": len(edges),
        "face_count": len(faces),
    }


def extract_scene_snapshot() -> dict:
    depsgraph = bpy.context.evaluated_depsgraph_get()
    scene = bpy.context.scene
    objects = []
    for obj in scene.objects:
        if obj.type != "MESH":
            continue
        eval_obj = obj.evaluated_get(depsgraph)
        eval_mesh = eval_obj.to_mesh()
        world_corners = [list(obj.matrix_world @ Vector(c)) for c in obj.bound_box]
        mods = [
            {
                "name": m.name,
                "type": m.type,
                "show_viewport": bool(m.show_viewport),
                "width": float(getattr(m, "width", 0.0)) if m.type == "BEVEL" else None,
                "segments": int(getattr(m, "segments", 0)) if m.type == "BEVEL" else None,
            }
            for m in obj.modifiers
        ]
        objects.append(
            {
                "name": obj.name,
                "type": obj.type,
                "location": [float(v) for v in obj.location],
                "rotation_euler": [float(v) for v in obj.rotation_euler],
                "scale": [float(v) for v in obj.scale],
                "dimensions": [float(v) for v in obj.dimensions],
                "world_bbox_corners": world_corners,
                "modifiers": mods,
                "source_mesh": export_mesh_data(obj.data),
                "evaluated_mesh": export_mesh_data(eval_mesh),
            }
        )
        eval_obj.to_mesh_clear()

    return {
        "backend": "blender_bridge_temporary",
        "blender_version": bpy.app.version_string,
        "build_hash": bpy.app.build_hash.decode("utf-8", "replace")
        if isinstance(bpy.app.build_hash, bytes)
        else str(bpy.app.build_hash),
        "scene_name": scene.name,
        "frame": float(scene.frame_current),
        "units": {
            "system": scene.unit_settings.system,
            "scale_length": float(scene.unit_settings.scale_length),
            "length_unit": scene.unit_settings.length_unit,
        },
        "objects": objects,
    }


def cmd_create_demo_cube_bevel(params: dict) -> dict:
    # Start clean factory scene (remove default objects)
    bpy.ops.wm.read_factory_settings(use_empty=True)
    size = float(params.get("size", 2.0))
    width = float(params.get("bevel_width", 0.2))
    segments = int(params.get("bevel_segments", 1))
    save_blend = params.get("save_blend")

    bpy.ops.mesh.primitive_cube_add(size=size, location=(0.0, 0.0, 0.0))
    cube = bpy.context.active_object
    cube.name = "DemoCube"

    mod = cube.modifiers.new(name="Bevel", type="BEVEL")
    mod.width = width
    mod.segments = segments
    mod.affect = "EDGES"

    bpy.context.view_layer.update()
    snap = extract_scene_snapshot()

    if save_blend:
        out_p = Path(save_blend)
        out_p.parent.mkdir(parents=True, exist_ok=True)
        bpy.ops.wm.save_as_mainfile(filepath=str(out_p))
        snap["saved_blend"] = str(out_p)
    return snap


def cmd_inspect_scene(_params: dict) -> dict:
    return extract_scene_snapshot()


COMMANDS = {
    "create_demo_cube_bevel": cmd_create_demo_cube_bevel,
    "inspect_scene": cmd_inspect_scene,
}


def main() -> None:
    argv = sys.argv
    if "--" not in argv:
        print(json.dumps({"error": "Missing -- <cmd> <params_json> <out_json>"}))
        sys.exit(2)
    args = argv[argv.index("--") + 1 :]
    if len(args) < 3:
        print(json.dumps({"error": "Usage: -- <cmd> <params_json> <out_json>"}))
        sys.exit(2)
    cmd_name, params_raw, out_path = args[0], args[1], Path(args[2])
    if cmd_name not in COMMANDS:
        print(json.dumps({"error": f"Unknown command: {cmd_name}"}))
        sys.exit(3)
    params = json.loads(params_raw)
    result = COMMANDS[cmd_name](params)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    with out_path.open("w", encoding="utf-8") as f:
        json.dump(result, f, indent=2)
    print(f"[aether_bridge] {cmd_name} -> {out_path}")


if __name__ == "__main__":
    main()
