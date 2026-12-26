"""Explicit local-source strand translation, preserving strand shape and other points."""
import math,uuid,bpy
from array import array
from mathutils import Vector
from .curves import curve_page

def _vec3(v):
    if not isinstance(v,(list,tuple)) or len(v)!=3 or any(type(x) not in (int,float) or not math.isfinite(x) for x in v):
        raise ValueError("finite 3-vector required")
    return Vector(v)

def move_source_strands(obj,expected_session_id,expected_topology_signature,expected_position_signature,changes,max_displacement_world):
    from . import SESSION_ID
    if expected_session_id!=SESSION_ID:raise ValueError("stale session")
    if obj.type!="CURVES" or obj.mode!="OBJECT" or obj.library or obj.data.library or obj.data.users!=1 or len(obj.modifiers):
        raise ValueError("local single-user unmodified hair Curves required")
    if not isinstance(changes,list) or not 1<=len(changes)<=32:raise ValueError("1..32 strand changes required")
    if type(max_displacement_world) not in (int,float) or not math.isfinite(max_displacement_world) or max_displacement_world<0:
        raise ValueError("invalid maximum displacement")
    bpy.context.view_layer.update()
    before=curve_page(obj,"source",0,1,str(uuid.uuid4()),0,1,True)
    if before["topology_signature"]!=expected_topology_signature or before["position_signature"]!=expected_position_signature:
        raise ValueError("stale curve geometry fingerprint")
    data=obj.data;attr=data.attributes["position"].data
    orig=array("f",[0.0])*(len(data.points)*3);attr.foreach_get("vector",orig)
    predicted=array("f",orig);seen=set();touched=[];count=0;matrix=obj.matrix_world.to_3x3()
    for change in changes:
        if not isinstance(change,dict) or set(change)!={"curve_index","old_root","new_root"}:raise ValueError("malformed strand change")
        i=change["curve_index"]
        if type(i) is not int or i in seen or not 0<=i<len(data.curves):raise ValueError("invalid or duplicate strand")
        seen.add(i);strand=data.curves[i];first,n=strand.first_point_index,strand.points_length
        if n<2 or first+n>len(data.points):raise ValueError("invalid strand point range")
        count+=n
        if count>4096:raise ValueError("strand edit point budget exceeded")
        old,new=_vec3(change["old_root"]),_vec3(change["new_root"])
        actual_root=Vector(orig[3*first:3*first+3])
        if (old-actual_root).length>1e-7:raise ValueError("stale root coordinate")
        delta=new-actual_root;world=matrix@delta
        if not math.isfinite(world.length) or world.length>max_displacement_world+1e-7:raise ValueError("world displacement budget exceeded")
        for j in range(first,first+n):
            predicted[3*j:3*j+3]=array("f",Vector(orig[3*j:3*j+3])+delta)
            touched.append(j)
    try:
        # only explicit strand points are updated
        for j in touched:attr[j].vector=predicted[3*j:3*j+3]
        data.update_tag();obj.update_tag();bpy.context.view_layer.update()
        actual=array("f",[0.0])*len(orig);attr.foreach_get("vector",actual)
        if actual.tobytes()!=predicted.tobytes():raise RuntimeError("unexpected point coordinate changes")
        after=curve_page(obj,"source",0,1,str(uuid.uuid4()),0,1,True)
        if after["topology_signature"]!=expected_topology_signature:raise RuntimeError("unexpected topology change")
    except Exception:
        attr.foreach_set("vector",orig);data.update_tag();obj.update_tag();bpy.context.view_layer.update();raise
    return {"object_uid":obj.session_uid,"session_id":SESSION_ID,"curves_changed":sorted(seen),"points_changed":touched,
            "before_position_signature":expected_position_signature,"after_position_signature":after["position_signature"],
            "topology_signature":expected_topology_signature,"other_points_unchanged":True,
            "shape_preserved":"uniform local translation per selected strand, within Blender float storage precision"}
