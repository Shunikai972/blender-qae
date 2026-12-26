"""Explicit generated-float-image pixel repairs. No external files or image saves."""
import bpy,math,hashlib,struct,sys
from array import array
def _image(obj,slot,node_name):
    if type(slot) is not int or not 0<=slot<len(obj.material_slots):raise ValueError("invalid slot")
    mat=obj.material_slots[slot].material
    if mat is None or mat.node_tree is None:raise ValueError("material tree missing")
    if not isinstance(node_name,str):raise ValueError("node name required")
    node=mat.node_tree.nodes.get(node_name)
    if node is None or node.bl_idname!="ShaderNodeTexImage" or node.image is None:raise ValueError("image node missing")
    im=node.image
    if not im.has_data and (im.source=="GENERATED" or (im.source=="FILE" and im.packed_file is not None)):
        _=len(im.pixels)
    if not im.has_data or im.source not in ("GENERATED","FILE"):raise ValueError("image buffer unavailable")
    return im
def _buffer(image):
    w,h=image.size;c=image.channels
    if w<=0 or h<=0 or c<=0 or w*h*c>16_777_216 or len(image.pixels)!=w*h*c:raise ValueError("image buffer budget/layout unsupported")
    a=array("f",[0.0])*(w*h*c);image.pixels.foreach_get(a)
    return w,h,c,a
def _signature(image,w,h,c,buffer):
    b=array("f",buffer)
    if sys.byteorder!="little":b.byteswap()
    digest=hashlib.sha256(struct.pack("<3Q",w,h,c));digest.update(image.colorspace_settings.name.encode());digest.update(b"\0"+image.alpha_mode.encode());digest.update(b.tobytes());return digest.hexdigest()
def image_state(obj,slot,node_name,snapshot_id):
    im=_image(obj,slot,node_name);w,h,c,a=_buffer(im)
    return {"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"image_uid":im.session_uid,"dimensions":[w,h],"channels":c,
            "source":im.source,"is_float":bool(im.is_float),"image_signature":_signature(im,w,h,c,a),
            "coverage":"Blender pixel buffer and color-space metadata; no shader evaluation"}
def edit_image_pixels(obj,expected_session_id,slot,node_name,expected_signature,changes,max_delta):
    from . import SESSION_ID
    if expected_session_id!=SESSION_ID:raise ValueError("stale session")
    im=_image(obj,slot,node_name)
    if not (im.source=="GENERATED" or (im.source=="FILE" and im.packed_file is not None)) or not im.is_float or im.library or im.users!=1:raise ValueError("local single-user generated or packed float image required")
    if type(max_delta) not in (int,float) or not math.isfinite(max_delta) or max_delta<0:raise ValueError("invalid channel delta bound")
    if not isinstance(changes,list) or not 1<=len(changes)<=128:raise ValueError("1..128 changes required")
    w,h,c,orig=_buffer(im)
    if _signature(im,w,h,c,orig)!=expected_signature:raise ValueError("stale image signature")
    predicted=array("f",orig);seen=set()
    for change in changes:
        if not isinstance(change,dict) or set(change)!={"pixel_xy","old","new"}:raise ValueError("invalid pixel change")
        xy=change["pixel_xy"]
        if not isinstance(xy,list) or len(xy)!=2 or any(type(v) is not int for v in xy):raise ValueError("integer pixel coordinates required")
        x,y=xy
        if not 0<=x<w or not 0<=y<h or (x,y) in seen:raise ValueError("out-of-range/duplicate pixel")
        start=(y*w+x)*c;old,new=change["old"],change["new"]
        for vals in (old,new):
            if not isinstance(vals,list) or len(vals)!=c or any(type(v) not in (int,float) or not math.isfinite(v) for v in vals):raise ValueError("invalid channel value")
        if any(abs(old[i]-orig[start+i])>1e-6 for i in range(c)):raise ValueError("stale pixel value")
        if any(abs(new[i]-old[i])>max_delta+1e-7 for i in range(c)):raise ValueError("channel delta bound exceeded")
        predicted[start:start+c]=array("f",new);seen.add((x,y))
    try:
        im.pixels.foreach_set(predicted);im.update()
        _,_,_,actual=_buffer(im)
        if actual.tobytes()!=predicted.tobytes():raise RuntimeError("unexpected pixel buffer changes")
    except Exception:
        im.pixels.foreach_set(orig);im.update();raise
    return {"image_uid":im.session_uid,"before_signature":expected_signature,"after_signature":_signature(im,w,h,c,actual),
            "changed_pixels":[list(p) for p in sorted(seen)],"other_pixels_unchanged":True,"saved":False}

