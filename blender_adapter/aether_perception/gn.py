import bpy
import math

_SIMPLE = (bool, int, float, str)


def _socket_page(socket, direction):
    data = {
        "direction": direction,
        "identifier": getattr(socket, "identifier", ""),
        "name": socket.name,
        "type": getattr(socket, "type", ""),
        "linked": bool(socket.is_linked),
    }
    value = getattr(socket, "default_value", None)
    if isinstance(value, _SIMPLE) and not (isinstance(value,float) and not math.isfinite(value)):
        data["default"] = value
    return data


def _modifier_inputs(modifier, identifiers):
    try:
        inputs = modifier.properties.inputs
    except (AttributeError, RuntimeError):
        return "unavailable"
    if inputs is None:
        return "unavailable"
    result = {}
    for identifier in identifiers:
        try:
            item = getattr(inputs,identifier)
            value = item.value
        except (KeyError, IndexError, TypeError, AttributeError, RuntimeError):
            result[identifier] = "unavailable"
        else:
            result[identifier] = value if isinstance(value, _SIMPLE) and not (isinstance(value,float) and not math.isfinite(value)) else "unavailable"
    return result


def geometry_nodes_page(obj, modifier_name, offset, limit, snapshot_id):
    if type(offset) is not int or offset < 0:
        raise ValueError("offset must be a non-negative integer")
    if type(limit) is not int or not 1 <= limit <= 128:
        raise ValueError("limit must be an integer from 1 to 128")
    modifier = obj.modifiers.get(modifier_name)
    if modifier is None or modifier.type != "NODES":
        raise ValueError("exact named NODES modifier not found")
    group = modifier.node_group
    if not isinstance(group, bpy.types.GeometryNodeTree):
        raise TypeError("modifier node_group must be a GeometryNodeTree")
    nodes = group.nodes
    selected = [nodes[i] for i in range(offset,min(offset+limit,len(nodes)))]
    selected_ids = {node.name for node in selected}
    rows = []
    identifiers = []
    interface = getattr(group, "interface", None)
    if interface is not None:
        for item in getattr(interface, "items_tree", ()):
            if getattr(item, "item_type", None) == "SOCKET" and getattr(item, "in_out", None) == "INPUT":
                if len(identifiers)<128:identifiers.append(item.identifier)
    for index, node in enumerate(selected, offset):
        inputs = list(node.inputs)[:32]
        outputs = list(node.outputs)[:32]
        rows.append({
            "index": index,
            "name": node.name,
            "bl_idname": node.bl_idname,
            "label": node.label,
            "mute": node.mute,"group_tree":node.node_tree.name if getattr(node,"node_tree",None) else None,
            "inputs": [_socket_page(s, "input") for s in inputs],
            "outputs": [_socket_page(s, "output") for s in outputs],
            "inputs_truncated": len(node.inputs) > 32,
            "outputs_truncated": len(node.outputs) > 32,
        })
    identifiers = list(dict.fromkeys(identifiers))[:128]
    link_total=0;link_rows=[]
    for link in group.links:
        if link.from_node.name in selected_ids or link.to_node.name in selected_ids:
            link_total+=1
            if len(link_rows)<512:
                link_rows.append({"from_node":link.from_node.name,"from_socket":link.from_socket.identifier,
                                  "to_node":link.to_node.name,"to_socket":link.to_socket.identifier})
    return {
        "snapshot_id": snapshot_id,
        "object": obj.name,"object_uid":obj.session_uid,
        "modifier": modifier.name,
        "node_group": {"name": group.name, "bl_idname": group.bl_idname},
        "nodes": rows,
        "node_total": len(nodes),
        "nodes_truncated": offset + len(selected) < len(nodes),
        "links": link_rows,
        "link_total": link_total,
        "links_truncated": link_total > 512,
        "modifier_inputs": _modifier_inputs(modifier, identifiers),
    }
