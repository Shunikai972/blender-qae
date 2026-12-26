import bpy
import math
import hashlib
from array import array
import struct

_CAP = 256

def _f(value):
    try:
        value = float(value)
    except (TypeError, ValueError, OverflowError):
        return None
    return value if math.isfinite(value) else None

def _vec(value):
    return [_f(x) for x in value]

def _matrix(value):
    return [[_f(x) for x in row] for row in value]

def _world(matrix, co):
    p = [float(x) for x in co] + [1.0]
    return [_f(sum(float(matrix[r][c]) * p[c] for c in range(4))) for r in range(3)]

def _capped(values, count):
    out = [int(values[i]) for i in range(min(count, _CAP))]
    return out, count, count > _CAP

def mesh_page(obj, stage, domain, offset, limit, snapshot_id, include_topology_signature=False):
    if obj.type != "MESH": raise TypeError("mesh_page requires MESH")
    if stage not in ("source", "evaluated"):
        raise ValueError("invalid stage")
    if domain not in ("vertex", "edge", "face", "corner"):
        raise ValueError("invalid domain")
    if type(offset) is not int or offset < 0:
        raise ValueError("offset must be a non-negative strict int")
    if type(limit) is not int or not 1 <= limit <= 256:
        raise ValueError("limit must be a strict int in 1..256")
    if getattr(obj, "mode", None) == "EDIT":
        raise ValueError("source mesh is stale in edit mode")
    dg = bpy.context.evaluated_depsgraph_get() if stage == "evaluated" else None
    evaluated = None
    mesh = None
    try:
        if stage == "source":
            mesh, matrix = obj.data, obj.matrix_world
        else:
            evaluated = obj.evaluated_get(dg)
            mesh = evaluated.to_mesh(preserve_all_data_layers=True, depsgraph=dg)
            matrix = evaluated.matrix_world
        if mesh is None: raise ValueError("mesh data unavailable for selected stage")
        totals = {"vertex": len(mesh.vertices), "edge": len(mesh.edges),
                  "face": len(mesh.polygons), "corner": len(mesh.loops)}
        total = totals[domain]
        stop = min(total, offset + limit)
        items = []
        uv_layers = getattr(mesh, "uv_layers", [])
        uv_names = [layer.name for layer in uv_layers][:64]
        for index in range(offset, stop):
            if domain == "vertex":
                v = mesh.vertices[index]
                items.append({"index": index, "position_local": _vec(v.co),
                              "position_world": _world(matrix, v.co), "normal_local": _vec(v.normal)})
            elif domain == "edge":
                e = mesh.edges[index]
                items.append({"index": index, "vertex_ids": [int(v) for v in e.vertices]})
            elif domain == "face":
                f = mesh.polygons[index]
                vertices, vertex_count, vertices_truncated = _capped(f.vertices, len(f.vertices))
                loops, loop_count, loops_truncated = _capped(
                    range(f.loop_start, f.loop_start + f.loop_total), f.loop_total)
                items.append({
                    "index": index, "vertex_ids": vertices, "loop_ids": loops,
                    "vertex_count": vertex_count, "loop_count": loop_count,
                    "vertex_ids_truncated": vertices_truncated, "loop_ids_truncated": loops_truncated,
                    "center_local": _vec(f.center), "center_world": _world(matrix, f.center),
                    "material_index": int(f.material_index), "normal_local": _vec(f.normal),
                    "area_local": _f(f.area), "smooth": bool(f.use_smooth)})
            else:
                loop = mesh.loops[index]
                uv = {layer.name: (_vec(layer.data[index].uv) if index < len(layer.data) else None)
                      for layer in list(uv_layers)[:64]}
                items.append({"index": index, "vertex_index": int(loop.vertex_index),
                              "edge_index": int(loop.edge_index), "uv": uv})
        for row in items: row["element_id"] = f"{snapshot_id}:{obj.session_uid}:{stage}:{domain}:{row['index']}"
        result = {
            "object_session_uid": getattr(obj, "session_uid", None), "name": obj.name,
            "matrix_world": _matrix(matrix), "stage": stage, "snapshot_id": snapshot_id,
            "domain": domain, "items": items,
            "metadata": {"totals": totals, "total": total, "offset": offset,
                         "next_offset": stop if stop < total else None, "uv_layer_names": uv_names, "uv_layer_total":len(uv_layers),
                         "material_slots": [slot.material.name if slot.material else None
                                            for slot in (evaluated if evaluated is not None else obj).material_slots]}}
        if include_topology_signature:
            if len(mesh.vertices)>1_000_000 or len(mesh.edges)>2_000_000 or len(mesh.loops)>4_000_000 or len(mesh.polygons)>500_000:
                raise ValueError("topology signature budget exceeded")
            digest=hashlib.sha256(struct.pack("<4Q",len(mesh.vertices),len(mesh.edges),len(mesh.polygons),len(mesh.loops)))
            for coll,prop,width in [(mesh.edges,"vertices",2),(mesh.loops,"vertex_index",1),(mesh.polygons,"loop_start",1),(mesh.polygons,"loop_total",1)]:
                values=array("i",[0])*(len(coll)*width)
                coll.foreach_get(prop,values)
                if __import__("sys").byteorder!="little":values.byteswap()
                digest.update(values.tobytes())
            result["topology_signature"]=digest.hexdigest()
            coordinates=array("f",[0.0])*(len(mesh.vertices)*3)
            mesh.vertices.foreach_get("co",coordinates)
            if __import__("sys").byteorder!="little":coordinates.byteswap()
            position_digest=hashlib.sha256(coordinates.tobytes())
            position_digest.update(struct.pack("<16d",*[float(x) for row in matrix for x in row]))
            result["position_signature"]=position_digest.hexdigest()
        data_uid = getattr(obj.data, "session_uid", None) if stage == "source" else None
        if data_uid is not None:
            result["data_session_uid"] = data_uid
        return result
    finally:
        if evaluated is not None and mesh is not None:
            evaluated.to_mesh_clear()
