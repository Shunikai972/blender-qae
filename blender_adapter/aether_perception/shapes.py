import bpy
import math

def _f(value):
    value = float(value)
    if not math.isfinite(value):
        raise ValueError("non-finite shape-key data")
    return value

def _v(value):
    return [_f(component) for component in value]

def shape_key_page(obj, key_name, offset, limit, snapshot_id):
    if not isinstance(obj, bpy.types.Object) or obj.type != "MESH":
        raise TypeError("obj must be a MESH object")
    if obj.mode != "OBJECT":
        raise ValueError("obj must be in OBJECT mode")
    if isinstance(offset, bool) or not isinstance(offset, int) or offset < 0:
        raise ValueError("offset must be a non-negative integer")
    if isinstance(limit, bool) or not isinstance(limit, int) or not 1 <= limit <= 256:
        raise ValueError("limit must be an integer in 1..256")
    if key_name is not None and not isinstance(key_name, str):
        raise TypeError("key_name must be None or an exact key name")
    shape_keys = obj.data.shape_keys
    blocks = shape_keys.key_blocks if shape_keys is not None else []
    source = {
        "object": obj.name,
        "session_uid": obj.session_uid,
        "snapshot_id": snapshot_id,
        "scope": "obj.data.shape_keys",
    }
    if key_name is None:
        return {"source": source, "keys": [
            {
                "name": key.name,
                "value": _f(key.value),
                "relative_key": key.relative_key.name if key.relative_key else None,
                "vertex_count": len(key.data),
                "slider_min": _f(key.slider_min),
                "slider_max": _f(key.slider_max),
            }
            for key in blocks[offset:offset+limit]
        ],"offset":offset,"total":len(blocks),"next_offset":min(offset+limit,len(blocks)) if offset+limit<len(blocks) else None}
    key = blocks.get(key_name) if shape_keys is not None else None
    if key is None:
        raise ValueError("unknown shape key: " + key_name)
    reference = key.relative_key
    page = []
    for index in range(offset, min(offset + limit, len(key.data))):
        co = _v(key.data[index].co)
        has_reference = reference is not None and index < len(reference.data)
        basis_co = _v(reference.data[index].co) if has_reference else None
        delta = [_f(a - b) for a, b in zip(co, basis_co)] if basis_co is not None else None
        page.append({"index": index, "co": co, "reference_co": basis_co, "delta_local": delta,"element_id":f"{snapshot_id}:{obj.session_uid}:source:shape_key:{key.name}:{index}"})
    return {
        "source": source,
        "key": key.name, "reference_key":reference.name if reference else None,"stage":"source",
        "offset": offset,
        "limit": limit,
        "vertex_count": len(key.data),
        "page": page,
    }
