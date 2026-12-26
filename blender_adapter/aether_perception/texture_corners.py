"""Face corner UV → texture buffer coordinates for simple direct UV image mapping.
Reject shader vector transforms, projection modes and unsupported image sources.
This does not evaluate Blender shader filtering, derivatives or appearance.
"""
import bpy,math
from .images import image_samples

def texture_corners(obj,face_index,node_name,snapshot_id,limit=64):
    if obj.type!="MESH" or obj.mode!="OBJECT":raise ValueError("source object-mode mesh required")
    if type(face_index) is not int or not 0<=face_index<len(obj.data.polygons):raise ValueError("face index out of range")
    if type(limit) is not int or not 1<=limit<=128:raise ValueError("invalid corner limit")
    if not isinstance(node_name,str):raise ValueError("image node name required")
    m=obj.data;f=m.polygons[face_index];slot=f.material_index
    if not 0<=slot<len(obj.material_slots):raise ValueError("material slot missing")
    mat=obj.material_slots[slot].material
    if mat is None or mat.node_tree is None:raise ValueError("material node tree missing")
    node=mat.node_tree.nodes.get(node_name)
    if node is None or node.bl_idname!="ShaderNodeTexImage" or node.image is None:raise ValueError("image texture node missing")
    if node.projection!="FLAT":raise ValueError("only flat UV projection supported")
    vector=node.inputs.get("Vector");uv_name=None
    if vector is not None and vector.is_linked:
        links=list(vector.links)
        if len(links)!=1:raise ValueError("ambiguous vector input")
        link=links[0];up=link.from_node
        if up.bl_idname=="ShaderNodeUVMap":
            uv_name=up.uv_map or None
        elif up.bl_idname=="ShaderNodeTexCoord" and link.from_socket.identifier=="UV":
            uv_name=None
        else:raise ValueError("non-direct UV input; inspect material trace")
    uv=m.uv_layers.get(uv_name) if uv_name is not None else m.uv_layers.active_render if hasattr(m.uv_layers,"active_render") else m.uv_layers.active
    if uv is None:raise ValueError("UV layer missing")
    # Render UV layer, when selected by the default coordinate, not edit-active if different.
    if uv_name is None:
        uv=next((x for x in m.uv_layers if x.active_render),uv)
    w,h=node.image.size
    if w<=0 or h<=0:raise ValueError("image buffer unavailable")
    def wrap(v):
        if node.extension=="REPEAT":return v%1
        if node.extension=="MIRROR":
            t=v%2;return t if t<=1 else 2-t
        if node.extension=="CLIP" and not 0<=v<=1:return None
        if node.extension in ("EXTEND","CLIP"):return min(1.0,max(0.0,v))
        raise ValueError("unsupported texture extension mode")
    items=[];coords=[]
    for i in range(f.loop_start,f.loop_start+min(f.loop_total,limit)):
        u,v=(float(x) for x in uv.data[i].uv)
        if not math.isfinite(u) or not math.isfinite(v):raise ValueError("nonfinite UV coordinate")
        x,y=wrap(u),wrap(v);pix=None
        if x is not None and y is not None:
            pix=[min(w-1,int(x*w)),min(h-1,int(y*h))];coords.append(pix)
        items.append({"corner":i,"vertex_index":m.loops[i].vertex_index,"uv":[u,v],"pixel_xy":pix})
    samples=image_samples(obj,slot,node_name,coords,snapshot_id) if coords else {"samples":[]}
    values=iter(samples["samples"])
    for row in items:row["buffer_texel"]=next(values)["values"] if row["pixel_xy"] is not None else None
    return {"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"stage":"source","face_index":face_index,
            "material_index":slot,"uv_layer":uv.name,"image_name":node.image.name,"extension":node.extension,
            "corners":items,"corner_total":f.loop_total,"truncated":f.loop_total>limit,
            "coverage":"direct flat UV coordinate mapping to nearest containing image texel; not actual filtered shader output"}
