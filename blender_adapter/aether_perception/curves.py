import math
import bpy
import hashlib,struct,sys
from array import array

def _clean(value):
    try:
        result = float(value) if isinstance(value, (int, float)) else [float(v) for v in value]
        values = result if isinstance(result, list) else [result]
        if not all(math.isfinite(v) for v in values): return None
        return result
    except (TypeError, ValueError, OverflowError): return None

def _vector(value):
    result = _clean(value)
    return result if isinstance(result, list) and len(result) == 3 else None

def _local(point):
    try: return _vector(point.position)
    except AttributeError: return None

def _world(obj, point):
    try: return _vector(obj.matrix_world @ point.position)
    except Exception: return None

def _name(value):
    name = getattr(value, "name", value)
    return name if isinstance(name, str) else None

def _attribute(data, index):
    attributes = getattr(data, "attributes", None)
    if attributes is None: return None
    try: attribute = attributes.get("surface_uv_coordinate")
    except AttributeError:
        try: attribute = attributes["surface_uv_coordinate"]
        except (KeyError, TypeError): return None
    if attribute is None: return None
    try: item = attribute.data[index]
    except (AttributeError, IndexError, KeyError, TypeError): return None
    for key in ("vector", "value", "color"):
        if hasattr(item, key): return _clean(getattr(item, key))
    return None

def _length(obj, points, first, count):
    if count <= 1: return 0.0
    if count > 10000: return None
    world = [_world(obj, points[first + i]) for i in range(count)]
    if any(p is None for p in world): return None
    length = sum(math.dist(a, b) for a, b in zip(world, world[1:]))
    return length if math.isfinite(length) else None

def _integer(value, name, low, high=None):
    if isinstance(value, bool) or not isinstance(value, int) or value < low or (high is not None and value > high):
        raise ValueError(f"{name} is outside its allowed range")

def curve_page(obj, stage, offset, limit, snapshot_id, point_offset=0, point_limit=256, include_signature=False):
    if getattr(obj, "type", None) != "CURVES": raise TypeError("curve_page requires CURVES")
    _integer(offset, "offset", 0)
    _integer(limit, "limit", 1, 128)
    _integer(point_offset, "point_offset", 0)
    _integer(point_limit, "point_limit", 1, 256)
    if stage not in ("source","evaluated"): raise ValueError("invalid stage")
    if obj.mode == "EDIT": raise ValueError("curve source/evaluation may be stale in edit mode")
    source = obj.data
    geometry = None
    target_obj = obj
    if stage == "evaluated":
        target_obj = obj.evaluated_get(bpy.context.evaluated_depsgraph_get())
        geometry = target_obj.evaluated_geometry()
        data = geometry.curves
        if data is None: raise ValueError("evaluated geometry has no curves component")
    else:
        data = source
    curves, points = data.curves, data.points
    surface_name = _name(getattr(source,"surface",None))
    strands = []
    end = min(offset+limit,len(curves))
    if limit*point_limit > 8192: raise ValueError("strand-point page budget exceeds 8192")
    for curve_index in range(offset,end):
        curve = curves[curve_index]
        first, count = curve.first_point_index, curve.points_length
        if first < 0 or count < 0 or first+count>len(points): raise ValueError("invalid curve point range")
        root_local = _local(points[first]) if count else None
        root_world = _world(target_obj,points[first]) if count else None
        tip_local = _local(points[first+count-1]) if count else None
        tip_world = _world(target_obj,points[first+count-1]) if count else None
        rows=[]
        attribute=data.attributes.get("surface_uv_coordinate")
        uv = _attribute(data,curve_index) if attribute is not None and attribute.domain=="CURVE" else None
        for local_index in range(point_offset,min(point_offset+point_limit,count)):
            global_index=first+local_index; point=points[global_index]
            rows.append({"global_index":global_index,"local_index":local_index,"position_local":_local(point),
                         "position_world":_world(target_obj,point),"radius":_clean(point.radius),
                         "element_id":f"{snapshot_id}:{obj.session_uid}:{stage}:point:{global_index}"})
        length=_length(target_obj,points,first,count)
        issues=[]
        if count==0:issues.append("empty_strand")
        elif count==1:issues.append("single_point_strand")
        elif length==0.0:issues.append("zero_length_strand")
        if root_world is None and count:issues.append("invalid_root_position")
        strands.append({"curve_index":curve_index,"scope_id":f"{snapshot_id}:{obj.session_uid}:{stage}:curve:{curve_index}",
                        "first_point_index":first,"points_length":count,"root_local":root_local,"root_world":root_world,
                        "tip_local":tip_local,"tip_world":tip_world,"length_world":length,"surface_object":surface_name,
                        "surface_uv_coordinate":uv,"point_offset":point_offset,
                        "next_point_offset":point_offset+len(rows) if point_offset+len(rows)<count else None,
                        "points":rows,"issues":issues})
    result={"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"object_name":_name(obj),"stage":stage,
            "surface_object":surface_name,"total_curves":len(curves),"total_points":len(points),
            "offset":offset,"next_offset":end if end<len(curves) else None,"strands":strands}
    if include_signature:
        if len(curves)>500000 or len(points)>2_000_000:raise ValueError("curve signature budget exceeded")
        topo=hashlib.sha256(struct.pack("<2Q",len(curves),len(points)))
        for strand in curves:topo.update(struct.pack("<2Q",strand.first_point_index,strand.points_length))
        co=array("f",[0.0])*(len(points)*3)
        data.attributes["position"].data.foreach_get("vector",co)
        if sys.byteorder!="little":co.byteswap()
        digest=hashlib.sha256(co.tobytes());digest.update(struct.pack("<16d",*[float(x) for row in target_obj.matrix_world for x in row]))
        result["topology_signature"]=topo.hexdigest();result["position_signature"]=digest.hexdigest()
    return result
