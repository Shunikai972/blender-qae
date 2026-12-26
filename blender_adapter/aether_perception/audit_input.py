"""Bounded full mesh handoff from official Blender to local Rust audits.
Not an LLM payload: use the compact Rust report. All geometry is in Blender
world units, no network, no scene mutation, no writes without explicit path.
"""
from __future__ import annotations
import bpy
import json
import uuid
from pathlib import Path

def audit_input(obj,stage="source",expect_closed=False,snapshot_id=None):
    if obj.type!="MESH" or obj.mode=="EDIT":
        raise ValueError("object-mode MESH required")
    if stage not in ("source","evaluated") or type(expect_closed) is not bool:
        raise ValueError("invalid stage or expect_closed")
    target=obj;mesh=None
    try:
        if stage=="evaluated":
            dg=bpy.context.evaluated_depsgraph_get();target=obj.evaluated_get(dg)
            mesh=target.to_mesh(preserve_all_data_layers=True,depsgraph=dg)
        else:
            mesh=obj.data
        if mesh is None:raise ValueError("no mesh at selected stage")
        if len(mesh.vertices)>1_000_000 or len(mesh.polygons)>500_000 or len(mesh.loops)>4_000_000:
            raise ValueError("mesh audit budget exceeded")
        if len(mesh.uv_layers)*len(mesh.loops)>4_000_000:
            raise ValueError("UV audit budget exceeded")
        matrix=target.matrix_world
        return {"snapshot_id":snapshot_id or str(uuid.uuid4()),"object_uid":obj.session_uid,"stage":stage,"name":obj.name,
                "coordinate_space":"world","unit_scale_length":bpy.context.scene.unit_settings.scale_length,
                "expect_closed":expect_closed,
                "vertices":[list(matrix @ v.co) for v in mesh.vertices],
                "edges":[list(e.vertices) for e in mesh.edges],
                "faces":[{"vertices":list(p.vertices),"material_index":p.material_index,"smooth":p.use_smooth} for p in mesh.polygons],
                "material_slots":[s.material.name if s.material else "" for s in target.material_slots],
                "uv_layers":[{"name":uv.name,"face_corner_uvs":[[list(uv.data[i].uv) for i in p.loop_indices] for p in mesh.polygons]} for uv in mesh.uv_layers]}
    finally:
        if stage=="evaluated" and mesh is not None:target.to_mesh_clear()

def write_audit_input(obj,path,stage="source",expect_closed=False,snapshot_id=None):
    data=audit_input(obj,stage,expect_closed,snapshot_id)
    with Path(path).open("x",encoding="utf-8") as f:json.dump(data,f,allow_nan=False,separators=(",",":"))
    return {"snapshot_id":data["snapshot_id"],"object_uid":data["object_uid"],"stage":stage,
            "vertex_count":len(data["vertices"]),"face_count":len(data["faces"])}
