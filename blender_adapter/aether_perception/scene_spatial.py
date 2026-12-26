"""Bounded evaluated world-space scene broad phase; not a collision detector."""
from __future__ import annotations
import math
import bpy
from mathutils import Vector

_GEOMETRY={"MESH","CURVE","SURFACE","FONT","META","CURVES","POINTCLOUD","VOLUME"}

def _bounds(o,dg):
    e=o.evaluated_get(dg)
    box=e.bound_box
    if box is None or len(box)!=8 or all(tuple(v)==(-1.,-1.,-1.) for v in box):
        return None
    pts=[e.matrix_world @ Vector(v) for v in box]
    if any(not math.isfinite(float(x)) for p in pts for x in p):return None
    return [[min(p[k] for p in pts) for k in range(3)],[max(p[k] for p in pts) for k in range(3)]]

def _geometry():
    return sorted((o for o in bpy.context.scene.objects if o.type in _GEOMETRY),key=lambda o:o.session_uid)

def _page(offset,limit):
    if type(offset) is not int or offset<0 or type(limit) is not int or not 1<=limit<=128:
        raise ValueError("invalid page")

def scene_bounds(snapshot_id,offset=0,limit=64):
    _page(offset,limit)
    dg=bpy.context.evaluated_depsgraph_get();objects=_geometry();rows=[]
    for o in objects[offset:offset+limit]:
        box=_bounds(o,dg)
        rows.append({"object_uid":o.session_uid,"object_name":o.name,"object_type":o.type,
                     "visible_in_view_layer":o.visible_get(),"bounds_world":box,
                     "size_world":None if box is None else [box[1][k]-box[0][k] for k in range(3)]})
    return {"snapshot_id":snapshot_id,"stage":"evaluated","total":len(objects),"offset":offset,
            "next_offset":offset+len(rows) if offset+len(rows)<len(objects) else None,"objects":rows,
            "coverage":"evaluated object bounding-box corners in world axes; instances not separately included"}

def nearby(obj,snapshot_id,radius_world=1.0,limit=64,visible_only=False):
    _page(0,limit)
    if type(radius_world) not in (int,float) or not math.isfinite(radius_world) or radius_world<0 or type(visible_only) is not bool:
        raise ValueError("invalid radius or visibility filter")
    dg=bpy.context.evaluated_depsgraph_get()
    if obj.type not in _GEOMETRY:raise ValueError("geometry target required")
    a=_bounds(obj,dg)
    if a is None:raise ValueError("target bounds unavailable")
    objects=_geometry()
    if len(objects)>100000:raise ValueError("scene geometry budget exceeded")
    rows=[];skipped=0
    for other in objects:
        if other.session_uid==obj.session_uid:continue
        if visible_only and not other.visible_get():continue
        b=_bounds(other,dg)
        if b is None:skipped+=1;continue
        separation=[max(a[0][k]-b[1][k],b[0][k]-a[1][k],0.0) for k in range(3)]
        gap=math.hypot(*separation)
        if gap>radius_world:continue
        overlap=[max(0.0,min(a[1][k],b[1][k])-max(a[0][k],b[0][k])) for k in range(3)]
        rows.append({"object_uid":other.session_uid,"object_name":other.name,
                     "bounds_world":b,"aabb_gap_world":gap,"aabb_overlap_extent_world":overlap,
                     "aabb_overlaps_or_touches":gap==0.0,"visible_in_view_layer":other.visible_get()})
    rows.sort(key=lambda r:(r["aabb_gap_world"],r["object_uid"]))
    return {"snapshot_id":snapshot_id,"stage":"evaluated","object_uid":obj.session_uid,
            "target_bounds_world":a,"radius_world":float(radius_world),"candidate_count":len(rows),
            "skipped_unavailable_bounds":skipped,"truncated":len(rows)>limit,"candidates":rows[:limit],
            "coverage":"AABB broad-phase gap is a lower bound, overlap is only a candidate, not confirmed surface contact or collision. Use compare_pair for narrow phase."}
