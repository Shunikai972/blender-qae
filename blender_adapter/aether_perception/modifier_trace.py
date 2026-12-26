"""Explicit diagnostic evaluation of modifier prefixes on an unsaved child scene.
Temporarily toggles show_viewport, then restores every flag. Not used in live
read-only mode; the effect is observed with the remainder of the real scene
fixed, not a proof of independent causal contribution.
"""
import bpy
from .mesh import mesh_page

def modifier_trace(obj,snapshot_id,max_modifiers=16):
    if obj.type!="MESH" or obj.mode!="OBJECT" or obj.library or obj.data.library:
        raise ValueError("local object-mode mesh required")
    if type(max_modifiers) is not int or not 1<=max_modifiers<=32:
        raise ValueError("invalid modifier limit")
    mods=list(obj.modifiers)
    if len(mods)>max_modifiers:raise ValueError("modifier trace budget exceeded")
    flags=[bool(m.show_viewport) for m in mods]
    rows=[]
    try:
        # Keep originally-disabled modifiers disabled; evaluate the active prefix.
        for n in range(len(mods)+1):
            for i,m in enumerate(mods):
                m.show_viewport=flags[i] and i<n
            obj.update_tag();bpy.context.view_layer.update()
            page=mesh_page(obj,"evaluated","vertex",0,1,f"{snapshot_id}:prefix:{n}",True)
            rows.append({"prefix":n,"last_modifier":mods[n-1].name if n else None,
                         "last_type":mods[n-1].type if n else None,
                         "originally_enabled":flags[n-1] if n else None,
                         "totals":page["metadata"]["totals"],"topology_signature":page["topology_signature"],
                         "position_signature":page["position_signature"]})
    finally:
        for i,m in enumerate(mods):m.show_viewport=flags[i]
        obj.update_tag();bpy.context.view_layer.update()
    restored=mesh_page(obj,"evaluated","vertex",0,1,f"{snapshot_id}:restored",True)
    if restored["topology_signature"]!=rows[-1]["topology_signature"] or restored["position_signature"]!=rows[-1]["position_signature"]:
        raise RuntimeError("modifier restore did not reproduce last observed geometry")
    return {"object_uid":obj.session_uid,"snapshot_id":snapshot_id,"prefixes":rows,"restored":True,
            "coverage":"evaluated modifier prefixes in disposable session; points/indices not generally mapped between prefixes"}
