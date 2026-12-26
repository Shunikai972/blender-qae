"""Explicit, bounded source-vertex repair. Not exposed by read-only capture.
Checks same live session, expected geometry/topology hashes and old positions,
then verifies no other vertex changed; rollback on failure. Never saves files.
"""
from array import array
import math
import uuid
import bpy
from mathutils import Vector
from .mesh import mesh_page

def _vec3(v):
    if not isinstance(v,(list,tuple)) or len(v)!=3 or any(type(x) not in (int,float) or not math.isfinite(x) for x in v):
        raise ValueError("finite 3-vector required")
    return tuple(float(x) for x in v)

def move_source_vertices(obj,expected_session_id,expected_topology_signature,expected_position_signature,changes,max_displacement_world,_max_changes=128):
    from . import SESSION_ID
    if expected_session_id!=SESSION_ID:
        raise ValueError("stale session")
    if obj.type!="MESH" or obj.mode!="OBJECT" or obj.data.users!=1 or obj.library or obj.data.library or obj.data.shape_keys is not None:
        raise ValueError("local single-user object-mode mesh without shape keys required")
    if len(obj.modifiers):
        raise ValueError("modifier stack present; explicit evaluated-to-source mapping required")
    if type(_max_changes) is not int or not 1<=_max_changes<=4096 or not isinstance(changes,list) or not 1<=len(changes)<=_max_changes:
        raise ValueError("change count exceeds limit")
    if type(max_displacement_world) not in (int,float) or not math.isfinite(max_displacement_world) or max_displacement_world<0:
        raise ValueError("invalid maximum displacement")
    bpy.context.view_layer.update()
    snapshot_id=str(uuid.uuid4())
    page=mesh_page(obj,"source","vertex",0,1,snapshot_id,True)
    if page["topology_signature"]!=expected_topology_signature or page["position_signature"]!=expected_position_signature:
        raise ValueError("stale geometry fingerprint")
    vertices=obj.data.vertices
    if len(vertices)>1_000_000:raise ValueError("geometry cap exceeded")
    orig=array("f",[0.0])*(3*len(vertices));vertices.foreach_get("co",orig)
    predicted=array("f",orig);seen=set();matrix=obj.matrix_world.to_3x3()
    for change in changes:
        if not isinstance(change,dict) or set(change)!={"index","old","new"}:raise ValueError("invalid change")
        i=change["index"]
        if type(i) is not int or i in seen or not 0<=i<len(vertices):raise ValueError("invalid or duplicate index")
        old,new=_vec3(change["old"]),_vec3(change["new"])
        if any(abs(old[k]-orig[3*i+k])>1e-7 for k in range(3)):raise ValueError("stale vertex value")
        rounded=array("f",new)
        delta=matrix @ (Vector(rounded)-Vector(orig[3*i:3*i+3]))
        if not math.isfinite(delta.length) or delta.length>max_displacement_world+1e-7:raise ValueError("world displacement budget exceeded")
        predicted[3*i:3*i+3]=rounded;seen.add(i)
    try:
        # only mutate the explicitly selected vertices
        for i in sorted(seen):vertices[i].co=predicted[3*i:3*i+3]
        obj.data.update();bpy.context.view_layer.update()
        actual=array("f",[0.0])*len(orig);vertices.foreach_get("co",actual)
        if actual.tobytes()!=predicted.tobytes():raise RuntimeError("unexpected source vertex changes")
        new_page=mesh_page(obj,"source","vertex",0,1,str(uuid.uuid4()),True)
        if new_page["topology_signature"]!=expected_topology_signature:raise RuntimeError("unexpected topology change")
    except Exception:
        vertices.foreach_set("co",orig);obj.data.update();bpy.context.view_layer.update()
        raise
    return {"object_uid":obj.session_uid,"session_id":SESSION_ID,"before_snapshot":snapshot_id,"after_snapshot":new_page["snapshot_id"],
            "before_position_signature":expected_position_signature,"after_position_signature":new_page["position_signature"],
            "topology_signature":expected_topology_signature,"touched_indices":sorted(seen),
            "changes":[{"index":i,"old":list(orig[3*i:3*i+3]),"new":list(actual[3*i:3*i+3])} for i in sorted(seen)],
            "other_source_vertices_unchanged":True}
