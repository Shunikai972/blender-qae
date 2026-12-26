import bpy
import math


def _bounds(offset, limit):
    if not isinstance(offset, int) or isinstance(offset, bool) or offset < 0:
        raise ValueError("offset must be a non-negative integer")
    if not isinstance(limit, int) or isinstance(limit, bool) or not 1 <= limit <= 256:
        raise ValueError("limit must be an integer from 1 to 256")
    return offset, limit


def _check(obj):
    if obj.type != "MESH" or obj.mode != "OBJECT":
        raise ValueError("mesh attributes require a MESH object in OBJECT mode")


def _id(snapshot_id, obj, stage, attribute, index):
    return f"{snapshot_id}:{obj.session_uid}:{stage}:{attribute}:{index}"


def _finite_scalar(value):
    return isinstance(value, (int, float)) and math.isfinite(value)


def _finite_vector(values):
    try:
        result = [float(value) for value in values]
    except (TypeError, ValueError):
        return None
    return result if all(math.isfinite(value) for value in result) else None


def _attribute_value(item, data_type):
    if data_type in {"FLOAT", "INT", "INT8", "BOOLEAN"}:
        value = getattr(item, "value", None)
        return value if _finite_scalar(value) else None
    if data_type in {"FLOAT_VECTOR", "FLOAT2"}:
        return _finite_vector(getattr(item, "vector", ()))
    if data_type in {"FLOAT_COLOR", "BYTE_COLOR"}:
        return _finite_vector(getattr(item, "color", ()))
    return None


def mesh_attribute_page(obj, stage, attribute_name, offset, limit, snapshot_id):
    _check(obj)
    offset, limit = _bounds(offset, limit)
    if stage not in ("source","evaluated"):raise ValueError("invalid stage")
    if attribute_name is not None and (not isinstance(attribute_name,str) or not attribute_name):raise ValueError("invalid attribute name")
    evaluated=None;mesh=obj.data
    if stage=="evaluated":
        dg=bpy.context.evaluated_depsgraph_get()
        evaluated=obj.evaluated_get(dg)
        mesh=evaluated.to_mesh(preserve_all_data_layers=True,depsgraph=dg)
    if mesh is None:raise ValueError("mesh unavailable")
    try:
        attributes = mesh.attributes
        if attribute_name is None:
            total = len(attributes)
            stop = min(total, offset + limit)
            rows = []
            for index in range(offset, stop):
                attribute = attributes[index]
                rows.append({
                    "id": _id(snapshot_id, obj, stage, attribute.name, index),
                    "index": index,
                    "name": attribute.name,
                    "domain": attribute.domain,
                    "data_type": attribute.data_type,
                    "length": len(attribute.data),
                })
            return {"attributes": rows, "total": total, "offset": offset, "limit": limit,"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"stage":stage,"next_offset":stop if stop<total else None}
        attribute = attributes.get(attribute_name)
        if attribute is None:
            raise ValueError("attribute not found: "+attribute_name)
        total = len(attribute.data)
        stop = min(total, offset + limit)
        rows = []
        for index in range(offset, stop):
            rows.append({
                "id": _id(snapshot_id, obj, stage, attribute_name, index),
                "index": index,
                "value": _attribute_value(attribute.data[index], attribute.data_type),
            })
        return {"attribute": attribute_name, "domain": attribute.domain,
                "data_type": attribute.data_type, "data": rows,
                "total": total, "offset": offset, "limit": limit,"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"stage":stage,"next_offset":stop if stop<total else None}
    finally:
        if evaluated is not None: evaluated.to_mesh_clear()


def vertex_weights_page(obj, offset, limit, snapshot_id):
    _check(obj)
    offset, limit = _bounds(offset, limit)
    source = obj.data
    groups = obj.vertex_groups
    rows=[]
    for vertex_index in range(offset,min(offset+limit,len(source.vertices))):
        vertex=source.vertices[vertex_index]
        weights=[]
        for j in range(min(64,len(vertex.groups))):
            group=vertex.groups[j]; gi=group.group
            weights.append({"group_index":gi,"group_name":groups[gi].name if 0<=gi<len(groups) else None,
                            "weight":group.weight if math.isfinite(group.weight) else None})
        rows.append({"vertex_index":vertex_index,"id":_id(snapshot_id,obj,"source","vertex_weights",vertex_index),
                     "group_count":len(vertex.groups),"weights":weights,"groups_truncated":len(vertex.groups)>64})
    return {"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"stage":"source","vertices":rows,
            "total":len(source.vertices),"offset":offset,"next_offset":offset+len(rows) if offset+len(rows)<len(source.vertices) else None}
