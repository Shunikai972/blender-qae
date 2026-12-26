import bpy
import math

def _n(value):
    try:
        value = float(value)
    except (TypeError, ValueError, OverflowError):
        return None
    return value if math.isfinite(value) else None

def _v(value):
    return [_n(x) for x in value]

def _m(value):
    return [[_n(x) for x in row] for row in value]

def armature_page(obj, stage, offset, limit, snapshot_id):
    if stage not in ("source", "evaluated"):
        raise ValueError("invalid stage")
    if obj is None or obj.type != "ARMATURE":
        raise ValueError("not armature")
    if obj.mode == "EDIT":
        raise ValueError("edit mode")
    try:
        if type(offset) is not int or offset<0 or type(limit) is not int or not 1<=limit<=128:raise ValueError("invalid page")
        source = obj if stage == "source" else obj.evaluated_get(
            bpy.context.evaluated_depsgraph_get())
        if source.type != "ARMATURE" or source.mode == "EDIT":
            raise ValueError("edit mode")
        rest_bones = source.data.bones
        pose_bones = source.pose.bones
    except (AttributeError, TypeError, ValueError, RuntimeError):
        raise ValueError("armature unavailable")
    page = [rest_bones[i] for i in range(offset,min(offset+limit,len(rest_bones)))]
    result = {
        "snapshot_id": snapshot_id, "session_uid": obj.session_uid,
        "stage": stage, "offset": offset, "limit": limit,
        "total": len(rest_bones), "next_offset": offset + len(page) if offset+len(page)<len(rest_bones) else None,
        "has_more": offset + len(page) < len(rest_bones), "bones": []}
    for rest in page:
        pose = pose_bones.get(rest.name)
        item = {
            "identity": {"snapshot_id": snapshot_id,
                         "session_uid": obj.session_uid, "stage": stage,
                         "bone": rest.name},
            "name": rest.name,
            "head_local": _v(rest.head_local),
            "tail_local": _v(rest.tail_local),
            "matrix_local": _m(rest.matrix_local),
            "parent": rest.parent.name if rest.parent else None,
            "deform": bool(rest.use_deform), "pose": None}
        if pose is not None:
            world = source.matrix_world
            item["pose"] = {
                "matrix": _m(pose.matrix), "matrix_world": _m(world @ pose.matrix),
                "head": _v(pose.head), "tail": _v(pose.tail),
                "head_world": _v(world @ pose.head),
                "tail_world": _v(world @ pose.tail),
                "rotation_mode": pose.rotation_mode,
                "constraints": [
                    {"name": c.name, "type": c.type,
                     "influence": _n(c.influence), "mute": bool(c.mute)}
                    for c in list(pose.constraints)[:64]]}
        result["bones"].append(item)
    return result
