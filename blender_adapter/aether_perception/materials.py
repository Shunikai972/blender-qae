import bpy
import math
from mathutils import Color, Vector

def _json_value(value):
    if value is None or isinstance(value, (bool, int, str)):
        return value
    if isinstance(value, float):
        return value if math.isfinite(value) else None
    if isinstance(value, (bpy.types.bpy_prop_array, Vector, Color)):
        return [_json_value(item) for item in value]
    return None

def _socket_data(socket, direction):
    data = {"identifier": socket.identifier, "name": socket.name,
            "type": socket.type, "direction": direction,
            "is_linked": socket.is_linked}
    if hasattr(socket, "default_value"):
        value = _json_value(socket.default_value)
        if value is not None:
            data["default_value"] = value
    return data

def _image_data(image):
    if image is None:
        return None
    return {"name": image.name, "colorspace": image.colorspace_settings.name,
            "size": list(image.size), "source": image.source,
            "packed": image.packed_file is not None}

def material_page(obj, slot, offset, limit, snapshot_id):
    if type(slot) is not int or type(offset) is not int or type(limit) is not int:
        raise TypeError("slot, offset and limit must be integers")
    if offset < 0:
        raise ValueError("offset must be non-negative")
    if not 1 <= limit <= 128:
        raise ValueError("limit must be in 1..128")
    slots = obj.material_slots
    if not 0 <= slot < len(slots):
        raise IndexError("material slot index out of range")
    material_slot = slots[slot]
    material = material_slot.material
    tree = material.node_tree if material is not None else None
    nodes = tree.nodes if tree is not None else []
    page = [(i,nodes[i]) for i in range(offset,min(offset+limit,len(nodes)))]
    page_names = {node.name for _, node in page}
    result_nodes = []
    for index, node in page:
        raw_sockets = [("input", s) for s in node.inputs]
        raw_sockets += [("output", s) for s in node.outputs]
        socket_total = len(raw_sockets)
        socket_items = [_socket_data(s, d) for d, s in raw_sockets[:64]]
        result_nodes.append({
            "name": node.name, "index": index, "element_id":f"{snapshot_id}:{obj.session_uid}:material:{slot}:node:{index}", "type": node.type,
            "bl_idname": node.bl_idname, "label": node.label, "mute": node.mute,
            "sockets": socket_items, "sockets_total": socket_total,
            "sockets_truncated": max(0, socket_total - 64),
            "image": _image_data(node.image) if node.type == "TEX_IMAGE" else None,
            "group_tree": node.node_tree.name if node.type == "GROUP" and node.node_tree else None,
        })
    link_items, link_total = [], 0
    if tree is not None:
        for link in tree.links:
            if link.from_node.name in page_names or link.to_node.name in page_names:
                link_total += 1
                if len(link_items)<512:
                    link_items.append({"from_node":link.from_node.name,"from_socket":link.from_socket.identifier,
                                       "to_node":link.to_node.name,"to_socket":link.to_socket.identifier})
    active = None
    if tree is not None:
        active = next((node for node in nodes
                       if node.bl_idname == "ShaderNodeOutputMaterial" and node.is_active_output), None)
    warning = None if tree is not None else "node tree not available"
    surface_linked = None
    if active is not None:
        surface = active.inputs.get("Surface")
        surface_linked = surface is not None and surface.is_linked
        if surface is None or not surface.is_linked:
            warning = "Active Material Output Surface input is disconnected"
    return {
        "snapshot_id": snapshot_id, "object_uid":obj.session_uid, "slot_index":slot,
        "material": {
            "name": material.name if material is not None else None,
            "session_uid": material.session_uid if material is not None else None,
            "link": material_slot.link,
            "node_tree": tree.name if tree is not None else None,
        },
        "surface": {"available": tree is not None, "active_output": active is not None,
                    "surface_linked": surface_linked, "warning": warning},
        "nodes": result_nodes,
        "pagination": {"offset": offset, "limit": limit, "total": len(nodes),
                       "returned": len(result_nodes),
                       "truncated": max(0, len(nodes) - offset - len(result_nodes))},
        "links": {"items": link_items, "total": link_total,
                  "truncated": max(0, link_total - 512)},
    }
