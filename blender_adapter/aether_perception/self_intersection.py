"""Localized non-adjacent triangle intersections using Blender's BVH callback.
Blocks bound worst-case overlap list size. Coplanar contacts and adjacent faces
are deliberately outside this diagnostic's claims.
"""
import bpy
from mathutils.bvhtree import BVHTree
from .mesh import _vec

def self_intersections(obj,stage,snapshot_id,limit=64):
    if obj.type!="MESH" or obj.mode!="OBJECT" or stage not in ("source","evaluated"):raise ValueError("object-mode mesh required")
    if type(limit) is not int or not 1<=limit<=256:raise ValueError("invalid result limit")
    ev=None;mesh=obj.data;target=obj
    try:
        if stage=="evaluated":
            ev=obj.evaluated_get(bpy.context.evaluated_depsgraph_get());target=ev;mesh=ev.to_mesh()
        if mesh is None:raise ValueError("mesh unavailable")
        if len(mesh.loops)>300000:raise ValueError("triangle scan budget exceeded")
        mesh.calc_loop_triangles()
        if len(mesh.loop_triangles)>50000:raise ValueError("triangle scan budget exceeded")
        coords=[target.matrix_world@v.co for v in mesh.vertices]
        ts=[]
        for i,t in enumerate(mesh.loop_triangles):
            ids=tuple(t.vertices);p=[coords[k] for k in ids]
            center=(p[0]+p[1]+p[2])/3
            ts.append((tuple(center),i,t.polygon_index,ids))
        ts.sort(key=lambda t:(t[0],t[1]))
        blocks=[]
        for start in range(0,len(ts),256):
            subset=ts[start:start+256];v=[];polys=[];mapping={}
            for _,_,_,ids in subset:
                tri=[]
                for idx in ids:
                    if idx not in mapping:mapping[idx]=len(v);v.append(coords[idx])
                    tri.append(mapping[idx])
                polys.append(tuple(tri))
            lo=[min(p[k] for p in v) for k in range(3)];hi=[max(p[k] for p in v) for k in range(3)]
            blocks.append((subset,BVHTree.FromPolygons(v,polys,all_triangles=True),lo,hi))
        count=0;rows=[];tested=0;overlap_candidates=0;complete=True
        for ai,(ta,a,alo,ahi) in enumerate(blocks):
            for bi in range(ai,len(blocks)):
                tb,b,blo,bhi=blocks[bi]
                if any(ahi[k]<blo[k] or bhi[k]<alo[k] for k in range(3)):continue
                tested+=1
                if tested>5000:complete=False;break
                for i,j in a.overlap(b):
                    overlap_candidates+=1
                    if overlap_candidates>1_000_000:complete=False;break
                    if ai==bi and i>=j:continue
                    va,idxa,fa,ida=ta[i];vb,idxb,fb,idb=tb[j]
                    if fa==fb or set(ida).intersection(idb):continue
                    count+=1
                    if len(rows)<limit:
                        rows.append({"triangle_a":idxa,"triangle_b":idxb,"face_a":fa,"face_b":fb,
                                     "vertex_ids_a":list(ida),"vertex_ids_b":list(idb),
                                     "face_id_a":f"{snapshot_id}:{obj.session_uid}:{stage}:face:{fa}",
                                     "face_id_b":f"{snapshot_id}:{obj.session_uid}:{stage}:face:{fb}",
                                     "triangle_center_world_a":list(va),"triangle_center_world_b":list(vb)})
                if not complete:break
            if not complete:break
        return {"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"stage":stage,"complete_scan":complete,
                "triangle_count":len(ts),"overlap_candidates_checked":min(overlap_candidates,1_000_000),"block_pairs_checked":min(tested,5000),"nonadjacent_intersection_triangle_pairs":count,
                "issues":rows,"issues_truncated":count>len(rows),
                "coverage":"Blender BVH triangle intersection; excludes same-face and shared-vertex pairs; coplanar overlap not guaranteed; centers are not intersection points"}
    finally:
        if ev is not None and mesh is not None:ev.to_mesh_clear()
