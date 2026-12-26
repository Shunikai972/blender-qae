"""Read-only material socket state plus a bounded explicit default-value edit.
The signature covers graph wiring and supported node socket state, not pixels,
drivers, shader execution or every property of Blender's node implementation.
"""
import bpy,json,hashlib,math
from .materials import _json_value

def _material(obj,slot):
    if type(slot) is not int or not 0<=slot<len(obj.material_slots):raise ValueError("invalid material slot")
    mat=obj.material_slots[slot].material
    if mat is None or mat.node_tree is None:raise ValueError("material node tree missing")
    return mat
def _socket(tree,node_name,identifier):
    if not isinstance(node_name,str) or not isinstance(identifier,str):raise ValueError("exact node and socket names required")
    node=tree.nodes.get(node_name)
    if node is None:raise ValueError("node missing")
    matches=[s for s in node.inputs if s.identifier==identifier]
    if len(matches)!=1:raise ValueError("unique input socket identifier required")
    return node,matches[0]
def _state(tree):
    if len(tree.nodes)>2048 or len(tree.links)>8192:raise ValueError("material signature budget exceeded")
    entries=[]
    for node in sorted(tree.nodes,key=lambda n:n.name):
        if len(node.inputs)+len(node.outputs)>512:raise ValueError("node socket budget exceeded")
        entries.append(("node",node.name,node.bl_idname,bool(node.mute)))
        for direction,sockets in (("in",node.inputs),("out",node.outputs)):
            for s in sockets:
                value=getattr(s,"default_value",None)
                encoded=_json_value(value)
                if isinstance(value,bpy.types.ID):encoded={"id_type":value.bl_rna.identifier,"session_uid":value.session_uid,"name":value.name}
                entries.append(("socket",node.name,direction,s.identifier,s.type,bool(s.is_linked),encoded))
    for l in sorted(tree.links,key=lambda l:(l.from_node.name,l.from_socket.identifier,l.to_node.name,l.to_socket.identifier)):
        entries.append(("link",l.from_node.name,l.from_socket.identifier,l.to_node.name,l.to_socket.identifier,bool(l.is_valid),bool(getattr(l,"is_muted",False))))
    return entries
def _digest(entries):
    return hashlib.sha256(json.dumps(entries,sort_keys=True,allow_nan=False,separators=(",",":")).encode()).hexdigest()
def socket_state(obj,slot,node_name,socket_identifier,snapshot_id):
    mat=_material(obj,slot);tree=mat.node_tree;node,s=_socket(tree,node_name,socket_identifier)
    return {"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"material_uid":mat.session_uid,"slot":slot,
            "node":node.name,"socket":s.identifier,"socket_type":s.type,"linked":bool(s.is_linked),
            "value":_json_value(getattr(s,"default_value",None)),"socket_state_signature":_digest(_state(tree)),
            "coverage":"graph wiring and supported socket defaults only; not full shader execution"}
def _numeric(value):
    if type(value) in (float,int) and math.isfinite(value):return value
    if isinstance(value,list) and 1<=len(value)<=4 and all(type(x) in (int,float) and math.isfinite(x) for x in value):return [float(x) for x in value]
    raise ValueError("finite numeric scalar or vector required")
def _close(a,b):
    if isinstance(a,list) and isinstance(b,list):return len(a)==len(b) and all(abs(x-y)<=1e-6 for x,y in zip(a,b))
    return type(a) in (int,float) and type(b) in (int,float) and abs(a-b)<=1e-6
def set_material_socket(obj,expected_session_id,slot,node_name,socket_identifier,expected_signature,old,new,max_delta):
    from . import SESSION_ID
    if expected_session_id!=SESSION_ID:raise ValueError("stale session")
    mat=_material(obj,slot)
    if mat.library or mat.users!=1 or obj.library:raise ValueError("shared or linked material not editable")
    tree=mat.node_tree;node,s=_socket(tree,node_name,socket_identifier)
    if s.is_linked or s.type not in ("VALUE","INT","RGBA","VECTOR"):raise ValueError("unsupported or linked input")
    before=_state(tree)
    if _digest(before)!=expected_signature:raise ValueError("stale socket state")
    previous=_numeric(_json_value(s.default_value));old=_numeric(old);new=_numeric(new)
    if not _close(previous,old):raise ValueError("stale socket value")
    if type(max_delta) not in (int,float) or not math.isfinite(max_delta) or max_delta<0:raise ValueError("invalid edit bound")
    delta=max(abs(x-y) for x,y in zip(old,new)) if isinstance(old,list) and isinstance(new,list) and len(old)==len(new) else abs(old-new) if type(old) in (int,float) and type(new) in (int,float) else math.inf
    if delta>max_delta:raise ValueError("socket edit bound exceeded")
    if s.type=="INT" and type(new) is not int:raise ValueError("integer socket requires int")
    key=("socket",node.name,"in",s.identifier)
    def others(entries):return [e for e in entries if e[:4]!=key]
    try:
        s.default_value=new
        bpy.context.view_layer.update()
        actual=_json_value(s.default_value);after=_state(tree)
        if not _close(actual,new) or others(before)!=others(after):raise RuntimeError("unexpected material socket changes or clamping")
    except Exception:
        s.default_value=previous;bpy.context.view_layer.update();raise
    return {"object_uid":obj.session_uid,"material_uid":mat.session_uid,"slot":slot,"node":node.name,"socket":s.identifier,
            "old":previous,"new":actual,"before_signature":expected_signature,"after_signature":_digest(after),"other_tracked_socket_state_unchanged":True}
