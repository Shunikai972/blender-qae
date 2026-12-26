"""Read-only material graph wiring trace, not shader execution/provenance."""
from collections import deque
from .materials import _json_value

def material_trace(obj,slot,node_name,socket_identifier,snapshot_id,max_depth=8):
    if type(slot) is not int or not 0<=slot<len(obj.material_slots):raise ValueError("invalid material slot")
    if type(max_depth) is not int or not 0<=max_depth<=16:raise ValueError("invalid depth")
    if not isinstance(node_name,str) or not isinstance(socket_identifier,str):raise ValueError("node and input identifier required")
    mat=obj.material_slots[slot].material
    if mat is None or mat.node_tree is None:raise ValueError("no node tree")
    tree=mat.node_tree
    if len(tree.nodes)>10000 or len(tree.links)>100000:raise ValueError("graph budget exceeded")
    node=tree.nodes.get(node_name)
    if node is None:raise ValueError("node not found")
    inputs=[s for s in node.inputs if s.identifier==socket_identifier]
    if len(inputs)!=1:raise ValueError("exact input identifier not found")
    start=inputs[0]
    incoming={}
    for link in tree.links:
        key=(link.to_node.name,link.to_socket.identifier)
        incoming.setdefault(key,[]).append(link)
    q=deque([(node, start, 0)]);seen=set();nodes={};links=[];truncated=False
    while q:
        n,s,d=q.popleft()
        key=(n.name,s.identifier)
        if key in seen:continue
        if len(seen)>=512 or (n.name not in nodes and len(nodes)>=128):
            truncated=True;break
        seen.add(key)
        nodes[n.name]={"name":n.name,"bl_idname":n.bl_idname,"depth":min(d,nodes.get(n.name,{}).get("depth",d)),
                       "group_boundary":n.type=="GROUP","group_tree":n.node_tree.name if n.type=="GROUP" and n.node_tree else None}
        if d>=max_depth:
            if incoming.get(key):truncated=True
            continue
        for link in incoming.get(key,[]):
            if len(links)>=256:truncated=True;break
            up=link.from_node
            links.append({"from_node":up.name,"from_socket":link.from_socket.identifier,"to_node":n.name,
                          "to_socket":s.identifier,"valid":bool(link.is_valid),"muted":bool(getattr(link,"is_muted",False))})
            if up.name not in nodes and len(nodes)>=128:truncated=True;continue
            nodes[up.name]={"name":up.name,"bl_idname":up.bl_idname,"depth":min(d+1,nodes.get(up.name,{}).get("depth",d+1)),
                            "group_boundary":up.type=="GROUP","group_tree":up.node_tree.name if up.type=="GROUP" and up.node_tree else None}
            if up.type=="GROUP":continue
            for inp in list(up.inputs)[:64]:
                if inp.is_linked and len(q)<512:q.append((up,inp,d+1))
        if len(links)>=256:break
    return {"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"slot":slot,
            "target":{"node":node.name,"input_identifier":start.identifier,"linked":bool(start.is_linked),
                      "default":_json_value(start.default_value) if hasattr(start,"default_value") else None},
            "nodes":list(nodes.values()),"links":links,"truncated":truncated,
            "coverage":"graph wiring only; group boundaries not traversed; no evaluated shader causality"}
