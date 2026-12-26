"""Guarded authored non-Basis relative shape-key vertex repair."""
import bpy,math,hashlib,struct,sys,uuid
from array import array
from mathutils import Vector
from .mesh import mesh_page

def _buffer(key):
    a=array("f",[0.0])*(len(key.data)*3);key.data.foreach_get("co",a);return a
def _hash(a):
    b=array("f",a)
    if sys.byteorder!="little":b.byteswap()
    return hashlib.sha256(b.tobytes()).hexdigest()
def _keys(obj):
    if obj.type!="MESH" or obj.mode!="OBJECT" or obj.data.shape_keys is None:raise ValueError("object-mode mesh with shape keys required")
    keys=obj.data.shape_keys
    if not keys.use_relative:raise ValueError("only relative shape keys supported")
    if len(keys.key_blocks)>128 or sum(len(k.data) for k in keys.key_blocks)>4_000_000:raise ValueError("shape key budget exceeded")
    return keys
def _all_hashes(keys):
    return {k.name:{"coordinates":_hash(_buffer(k)),"relative_key":k.relative_key.name if k.relative_key else None,"value":float(k.value)} for k in keys.key_blocks}
def state(obj,key_name,snapshot_id):
    keys=_keys(obj);key=keys.key_blocks.get(key_name)
    if key is None:raise ValueError("shape key not found")
    page=mesh_page(obj,"source","vertex",0,1,snapshot_id,True)
    h=_all_hashes(keys)
    return {"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"key_name":key.name,"topology_signature":page["topology_signature"],
            "shape_signature":hashlib.sha256(str(sorted(h.items())).encode()).hexdigest(),"key_coordinates_signature":h[key.name]["coordinates"],
            "relative_key":h[key.name]["relative_key"],"vertex_count":len(key.data),"coverage":"authored relative shape-key coordinates and key values"}
def repair(obj,expected_session_id,key_name,expected_topology_signature,expected_shape_signature,changes,max_displacement_world):
    from . import SESSION_ID
    if expected_session_id!=SESSION_ID:raise ValueError("stale session")
    keys=_keys(obj);key=keys.key_blocks.get(key_name)
    if obj.library or obj.data.library or obj.data.users!=1 or keys.library or keys.users!=1 or key is None or key==keys.reference_key:raise ValueError("local single-user non-Basis shape key required")
    if not isinstance(changes,list) or not 1<=len(changes)<=128:raise ValueError("invalid shape changes")
    if type(max_displacement_world) not in (int,float) or not math.isfinite(max_displacement_world) or max_displacement_world<0:raise ValueError("invalid displacement bound")
    bpy.context.view_layer.update()
    before=state(obj,key_name,str(uuid.uuid4()))
    if before["topology_signature"]!=expected_topology_signature or before["shape_signature"]!=expected_shape_signature:raise ValueError("stale shape signature")
    original=_buffer(key);predicted=array("f",original);others=_all_hashes(keys);seen=set()
    for c in changes:
        if not isinstance(c,dict) or set(c)!={"index","old","new"}:raise ValueError("invalid shape change")
        i=c["index"]
        if type(i) is not int or i in seen or not 0<=i<len(key.data):raise ValueError("invalid vertex")
        seen.add(i);old,new=c["old"],c["new"]
        for v in (old,new):
            if not isinstance(v,list) or len(v)!=3 or any(type(x) not in (int,float) or not math.isfinite(x) for x in v):raise ValueError("invalid position")
        if any(abs(old[k]-original[3*i+k])>1e-7 for k in range(3)):raise ValueError("stale key vertex")
        rounded=array("f",new);delta=obj.matrix_world.to_3x3()@(Vector(rounded)-Vector(original[3*i:3*i+3]))
        if not math.isfinite(delta.length) or delta.length>max_displacement_world+1e-7:raise ValueError("displacement budget exceeded")
        predicted[3*i:3*i+3]=rounded
    try:
        for i in sorted(seen):key.data[i].co=predicted[3*i:3*i+3]
        obj.data.update();obj.update_tag();bpy.context.view_layer.update()
        if _buffer(key).tobytes()!=predicted.tobytes():raise RuntimeError("unexpected key position changes")
        now=_all_hashes(keys)
        if {k:v for k,v in now.items() if k!=key.name}!={k:v for k,v in others.items() if k!=key.name}:raise RuntimeError("unexpected other shape key changes")
        after=state(obj,key_name,str(uuid.uuid4()))
        if after["topology_signature"]!=expected_topology_signature:raise RuntimeError("unexpected source topology")
    except Exception:
        key.data.foreach_set("co",original);obj.data.update();obj.update_tag();bpy.context.view_layer.update();raise
    return {"key_name":key.name,"object_uid":obj.session_uid,"changed_vertex_indices":sorted(seen),"other_shape_keys_unchanged":True,
            "before_signature":expected_shape_signature,"after_signature":after["shape_signature"]}
