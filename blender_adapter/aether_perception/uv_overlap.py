"""Read-only localized positive-area UV overlaps using Blender loop triangles.
Intentional stacked/mirrored UVs are not necessarily defects. UDIMs preserved.
"""
import bpy,math,heapq

def _cross(a,b,c):return (b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0])
def _area(poly):
    if len(poly)<3:return 0.0
    a=poly[0]
    return abs(sum(_cross(a,poly[i],poly[i+1]) for i in range(1,len(poly)-1)))*.5

def _clip(tri,against):
    if _cross(*against)<0:against=list(reversed(against))
    out=list(tri)
    for i in range(3):
        a,b=against[i],against[(i+1)%3];prev=out;out=[]
        if not prev:return out
        p=prev[-1];ps=_cross(a,b,p)
        for q in prev:
            qs=_cross(a,b,q)
            if (ps>=0)!=(qs>=0):
                t=ps/(ps-qs)
                out.append((p[0]+t*(q[0]-p[0]),p[1]+t*(q[1]-p[1])))
            if qs>=0:out.append(q)
            p,ps=q,qs
    return out

def uv_overlaps(obj,stage,layer_name,snapshot_id,limit=64,area_epsilon=1e-10):
    if obj.type!="MESH" or obj.mode!="OBJECT" or stage not in ("source","evaluated"):
        raise ValueError("object-mode mesh and explicit stage required")
    if type(limit) is not int or not 1<=limit<=256:raise ValueError("invalid limit")
    if type(area_epsilon) not in (int,float) or not math.isfinite(area_epsilon) or area_epsilon<=0:raise ValueError("positive epsilon required")
    ev=None;mesh=obj.data
    try:
        # calc_loop_triangles evaluates an internal tessellation cache, not topology.
        if stage=="evaluated":
            dg=bpy.context.evaluated_depsgraph_get();ev=obj.evaluated_get(dg);mesh=ev.to_mesh(preserve_all_data_layers=True,depsgraph=dg)
        if mesh is None:raise ValueError("mesh unavailable")
        if len(mesh.loops)>300000:raise ValueError("UV audit loop budget exceeded")
        if layer_name is not None and not isinstance(layer_name,str):raise ValueError("invalid layer name")
        uv=mesh.uv_layers.get(layer_name) if layer_name is not None else mesh.uv_layers.active
        if uv is None:return {"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"stage":stage,"available":False,"reason":"UV layer missing"}
        mesh.calc_loop_triangles()
        if len(mesh.loop_triangles)>50000:raise ValueError("UV triangle budget exceeded")
        tris=[];degenerate=0;bad=0
        for i,t in enumerate(mesh.loop_triangles):
            p=[tuple(uv.data[j].uv) for j in t.loops]
            if any(not math.isfinite(v) for q in p for v in q):bad+=1;continue
            if _area(p)<=area_epsilon:degenerate+=1;continue
            tris.append((min(q[0] for q in p),max(q[0] for q in p),min(q[1] for q in p),max(q[1] for q in p),i,t.polygon_index,p))
        tris.sort(key=lambda t:(t[0],t[4]))
        active={};expiry=[];pairs=0;overlaps=0;rows=[];complete=True;budget=1_000_000
        for index,t in enumerate(tris):
            while expiry and expiry[0][0]<=t[0]:
                _,j=heapq.heappop(expiry);active.pop(j,None)
            for s in active.values():
                pairs+=1
                if pairs>budget:complete=False;break
                if t[5]==s[5] or t[2]>=s[3] or s[2]>=t[3]:continue
                polygon=_clip(t[6],s[6]);area=_area(polygon)
                if area>area_epsilon:
                    overlaps+=1
                    if len(rows)<limit:
                        rows.append({"face_a":s[5],"face_b":t[5],"triangle_a":s[4],"triangle_b":t[4],
                                     "face_id_a":f"{snapshot_id}:{obj.session_uid}:{stage}:face:{s[5]}",
                                     "face_id_b":f"{snapshot_id}:{obj.session_uid}:{stage}:face:{t[5]}",
                                     "area_uv2":area,"overlap_polygon":polygon})
            if not complete:break
            active[index]=t;heapq.heappush(expiry,(t[1],index))
        return {"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"stage":stage,"layer":uv.name,"available":True,
                "complete_scan":complete,"candidate_pairs_checked":min(pairs,budget),"positive_triangle_overlap_pairs":overlaps,
                "degenerate_uv_triangles":degenerate,"nonfinite_uv_triangles":bad,"issues":rows,"issues_truncated":overlaps>len(rows),
                "coverage":"positive UV overlap; may be intentional stacking, not automatic defect; counts triangle pairs, not unique faces"}
    finally:
        if ev is not None and mesh is not None:ev.to_mesh_clear()
