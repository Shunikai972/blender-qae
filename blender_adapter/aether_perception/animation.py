"""Explicit time sampling on a disposable Blender session; restore original frame."""
import math,bpy
from . import capture,SESSION_ID

def sample_frames(frames,requests):
    if not isinstance(frames,list) or not 1<=len(frames)<=16:
        raise ValueError("1..16 frames required")
    if any(type(f) not in (int,float) or not math.isfinite(f) or not -1048574<=f<=1048574 for f in frames):
        raise ValueError("invalid frame")
    if frames!=sorted(set(frames)):
        raise ValueError("frames must be sorted and distinct")
    if not isinstance(requests,list) or not 1<=len(requests)<=8 or len(frames)*len(requests)>64:
        raise ValueError("animation request budget exceeded")
    # Keep response size bounded using the same read-only dispatcher.
    import json
    sc=bpy.context.scene
    previous=(sc.frame_current,sc.frame_subframe);out=[];size=0
    try:
        for f in frames:
            integer=math.floor(f);sc.frame_set(integer,subframe=f-integer)
            result=capture(requests)
            size+=len(json.dumps(result,allow_nan=False).encode("utf-8"))
            if size>4*1024*1024:raise ValueError("animated report budget exceeded")
            out.append({"frame":f,"capture":result})
    finally:
        sc.frame_set(previous[0],subframe=previous[1])
    return {"session_id":SESSION_ID,"samples":out,"restored_frame":previous[0]+previous[1],
            "scope":"observed dependency-graph state; no guarantee of deterministic uncached simulations"}
