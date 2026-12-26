"""Localized deformation metrics between explicit evaluated frame states.
Local-space edge stretch and polygon area ratios, not a universal rig verdict.
Only matching ordered topology signatures are comparable.
"""
import bpy,math,uuid,heapq
from .mesh import mesh_page

def deformation_report(obj,reference_frame,target_frame,max_ratio=1.5,min_ratio=.67,limit=64):
    if obj.type!="MESH" or obj.mode!="OBJECT":raise ValueError("object-mode mesh required")
    if any(type(f) not in (int,float) or not math.isfinite(f) or abs(f)>1048574 for f in (reference_frame,target_frame)):raise ValueError("invalid frame")
    if type(limit) is not int or not 1<=limit<=256:raise ValueError("invalid report limit")
    if any(type(r) not in (int,float) or not math.isfinite(r) for r in (max_ratio,min_ratio)) or not 0<min_ratio<=1<=max_ratio:raise ValueError("invalid stretch tolerances")
    sc=bpy.context.scene;original=(sc.frame_current,sc.frame_subframe);snapshot=str(uuid.uuid4())
    def observe(frame):
        n=math.floor(frame);sc.frame_set(n,subframe=frame-n)
        page=mesh_page(obj,"evaluated","vertex",0,1,snapshot+":"+str(frame),True)
        dg=bpy.context.evaluated_depsgraph_get();ev=obj.evaluated_get(dg);mesh=ev.to_mesh()
        if mesh is None:raise ValueError("mesh unavailable")
        try:
            if len(mesh.vertices)>300000 or len(mesh.edges)>600000 or len(mesh.polygons)>300000:raise ValueError("deformation budget exceeded")
            edges=[(tuple(e.vertices),float((mesh.vertices[e.vertices[0]].co-mesh.vertices[e.vertices[1]].co).length)) for e in mesh.edges]
            faces=[float(p.area) for p in mesh.polygons]
            if any(not math.isfinite(v) for _,v in edges) or any(not math.isfinite(v) for v in faces):raise ValueError("nonfinite metric")
            return page["topology_signature"],edges,faces
        finally:ev.to_mesh_clear()
    try:
        # Simulations may be cache-dependent; report observed state only.
        a,ae,af=observe(reference_frame);b,be,bf=observe(target_frame)
        if a!=b:raise ValueError("evaluated topology changed; no index correspondence")
        worst=[];count=0;undefined=0
        def add(kind,i,base,value,ids=None):
            nonlocal count,undefined
            if base<=1e-12:undefined+=1;return
            ratio=value/base
            if min_ratio<=ratio<=max_ratio:return
            count+=1
            r={"domain":kind,"index":i,"vertex_ids":ids,"reference":base,"target":value,"ratio":ratio,
               "measure":"edge_length_local" if kind=="edge" else "polygon_area_local"}
            key=(abs(math.log(max(ratio,1e-30))),count)
            if len(worst)<limit:heapq.heappush(worst,(key,r))
            elif key>worst[0][0]:heapq.heapreplace(worst,(key,r))
        for i,((ids,x),(_,y)) in enumerate(zip(ae,be)):add("edge",i,x,y,list(ids))
        for i,(x,y) in enumerate(zip(af,bf)):add("face",i,x,y)
        return {"object_uid":obj.session_uid,"snapshot_id":snapshot,"stage":"evaluated","reference_frame":reference_frame,"target_frame":target_frame,
                "topology_signature":a,"min_ratio":min_ratio,"max_ratio":max_ratio,"out_of_range_count":count,"undefined_reference_count":undefined,
                "worst":[r for _,r in sorted(worst,reverse=True,key=lambda v:v[0])],"coverage":"observed local edge and area ratios; intentionally stretched anatomy may be valid"}
    finally:sc.frame_set(original[0],subframe=original[1])
