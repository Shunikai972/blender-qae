"""Explicit, guarded EMITTER settings changes; simulation evaluation is separate."""
import math,json,hashlib,bpy
_FIELDS=("count","lifetime","particle_size","normal_factor","factor_random","velocity_factor","frame_start","frame_end")
def _settings(obj,system_name):
    if not isinstance(system_name,str):raise ValueError("system name required")
    ps=obj.particle_systems.get(system_name)
    if ps is None or ps.settings is None or ps.settings.type!="EMITTER":raise ValueError("legacy emitter settings required")
    return ps.settings
def _values(s):
    out={}
    for k in _FIELDS:
        if hasattr(s,k):
            x=getattr(s,k)
            if type(x) in (int,float) and math.isfinite(x):out[k]=x
    return out
def _signature(v):
    return hashlib.sha256(json.dumps(v,sort_keys=True,allow_nan=False).encode()).hexdigest()
def settings_state(obj,system_name,snapshot_id):
    s=_settings(obj,system_name);values=_values(s)
    return {"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"system_name":system_name,"settings_uid":s.session_uid,
            "values":values,"signature":_signature(values),"coverage":"selected source emitter properties only; evaluated cache/state reported separately"}
def repair_settings(obj,expected_session_id,system_name,expected_signature,property_name,old,new,max_delta):
    from . import SESSION_ID
    if expected_session_id!=SESSION_ID:raise ValueError("stale session")
    s=_settings(obj,system_name)
    if s.library or obj.library or s.users!=1 or s.animation_data is not None:raise ValueError("local unique unanimated emitter settings required")
    before=_values(s)
    if property_name not in before or _signature(before)!=expected_signature:raise ValueError("invalid property or stale settings")
    if any(type(x) not in (int,float) or not math.isfinite(x) for x in (old,new,max_delta)) or max_delta<0:
        raise ValueError("finite property values required")
    if abs(old-before[property_name])>1e-6 or abs(new-old)>max_delta+1e-7:raise ValueError("stale value or limit exceeded")
    if type(before[property_name]) is int and type(new) is not int:raise ValueError("integer required")
    if property_name=="count" and not 0<=new<=100000:raise ValueError("particle count budget exceeded")
    prop=s.bl_rna.properties[property_name]
    if new<prop.hard_min or new>prop.hard_max:raise ValueError("property outside RNA limits")
    try:
        setattr(s,property_name,new);obj.update_tag();bpy.context.view_layer.update()
        after=_values(s)
        if abs(after[property_name]-new)>1e-6 or any(v!=after.get(k) for k,v in before.items() if k!=property_name):raise RuntimeError("unexpected settings change/clamping")
    except Exception:
        setattr(s,property_name,before[property_name]);obj.update_tag();bpy.context.view_layer.update();raise
    return {"property":property_name,"old":before[property_name],"new":after[property_name],"before_signature":expected_signature,
            "after_signature":_signature(after),"other_tracked_settings_unchanged":True,
            "coverage":"source settings only; re-evaluate simulation at requested frames to measure actual result"}
