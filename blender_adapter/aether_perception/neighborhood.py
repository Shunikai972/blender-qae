import bpy

def face_neighborhood(obj, stage, face_index, offset, limit, snapshot_id):
    if stage not in ("source", "evaluated"):
        raise ValueError("stage must be source or evaluated")
    if obj.type != "MESH" or obj.mode != "OBJECT":
        raise ValueError("obj must be a MESH outside Edit Mode")
    if any(type(v) is not int for v in (face_index, offset, limit)):
        raise TypeError("face_index, offset and limit must be integers")
    if face_index < 0 or offset < 0 or not 1 <= limit <= 128:
        raise ValueError("invalid face_index, offset or limit")
    evaluated = None
    try:
        if stage == "evaluated":
            evaluated = obj.evaluated_get(bpy.context.evaluated_depsgraph_get())
            mesh = evaluated.to_mesh()
            world = evaluated.matrix_world
        else:
            mesh = obj.data
            world = obj.matrix_world
        if mesh is None:raise ValueError("mesh unavailable")
        if len(mesh.loops) > 1_000_000:
            raise ValueError("mesh loop cap exceeded")
        if face_index >= len(mesh.polygons):
            raise IndexError("face_index out of range")
        target = mesh.polygons[face_index]
        if target.loop_total > 4096:
            raise ValueError("target face loop cap exceeded")
        target_edges = {mesh.loops[i].edge_index for i in target.loop_indices}
        total = 0
        for poly in mesh.polygons:
            if poly.index != face_index and any(
                    mesh.loops[i].edge_index in target_edges for i in poly.loop_indices):
                total += 1
        neighbors = []
        ordinal = 0
        for poly in mesh.polygons:
            if poly.index == face_index:
                continue
            shared = {mesh.loops[i].edge_index for i in poly.loop_indices
                      if mesh.loops[i].edge_index in target_edges}
            if not shared:
                continue
            if offset <= ordinal < offset + limit:
                neighbors.append({
                    "face_index": poly.index, "element_id":f"{snapshot_id}:{obj.session_uid}:{stage}:face:{poly.index}",
                    "shared_edge_indices": sorted(shared),
                    "center_local": tuple(poly.center),
                    "center_world": tuple(world @ poly.center),
                    "normal_local": tuple(poly.normal),
                    "material_index": poly.material_index,
                    "use_smooth": poly.use_smooth,
                    "stage": stage,
                    "snapshot_id": snapshot_id,
                })
            ordinal += 1
        return {
            "stage": stage,
            "snapshot_id": snapshot_id,"object_uid":obj.session_uid,
            "target_face_index": face_index,
            "target_edge_indices": sorted(target_edges),
            "offset": offset,
            "limit": limit,
            "total_neighbors": total, "next_offset":offset+len(neighbors) if offset+len(neighbors)<total else None,
            "neighbors": neighbors,
        }
    finally:
        if evaluated is not None:
            evaluated.to_mesh_clear()
