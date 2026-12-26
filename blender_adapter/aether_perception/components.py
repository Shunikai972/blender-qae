"""Connected mesh islands, including disconnected lash/card meshes.
IDs are minimum vertex index in selected snapshot, not semantic labels.
"""
import bpy
from array import array
from .mesh import _vec

def component_page(obj,stage,offset,limit,snapshot_id,component_id=None):
    if obj.type!="MESH" or obj.mode!="OBJECT" or stage not in ("source","evaluated"):raise ValueError("object-mode mesh required")
    if type(offset) is not int or offset<0 or type(limit) is not int or not 1<=limit<=128:raise ValueError("invalid page")
    ev=None;mesh=obj.data;target=obj
    try:
        if stage=="evaluated":
            ev=obj.evaluated_get(bpy.context.evaluated_depsgraph_get());target=ev;mesh=ev.to_mesh()
        if mesh is None:raise ValueError("mesh unavailable")
        n=len(mesh.vertices)
        if n>500000 or len(mesh.edges)>1000000 or len(mesh.loops)>2000000:raise ValueError("component budget exceeded")
        parent=array("I",range(n));rank=bytearray(n)
        def find(a):
            while parent[a]!=a:parent[a]=parent[parent[a]];a=parent[a]
            return a
        def union(a,b):
            a,b=find(a),find(b)
            if a==b:return
            if rank[a]<rank[b]:a,b=b,a
            parent[b]=a
            if rank[a]==rank[b]:rank[a]+=1
        for e in mesh.edges:union(*e.vertices)
        for f in mesh.polygons:
            ids=f.vertices
            if ids:
                for j in range(1,len(ids)):union(ids[0],ids[j])
        minimum={}
        for i in range(n):
            r=find(i)
            if r not in minimum:minimum[r]=i
        ordered=sorted(minimum.values());idset=set(ordered[offset:offset+limit])
        if component_id is not None:
            if type(component_id) is not int or component_id not in ordered:raise ValueError("component not found in snapshot")
            ids=[component_id];idset={component_id}
        else:ids=ordered[offset:offset+limit]
        stats={i:{"component_id":i,"element_id":f"{snapshot_id}:{obj.session_uid}:{stage}:component:{i}","vertex_count":0,"edge_count":0,"face_count":0,
                  "bounds_world_min":[float("inf")]*3,"bounds_world_max":[float("-inf")]*3,"vertex_sample":[],"face_sample":[]} for i in ids}
        for v in mesh.vertices:
            mid=minimum[find(v.index)]
            if mid not in idset:continue
            r=stats[mid];r["vertex_count"]+=1;p=target.matrix_world@v.co
            for k in range(3):r["bounds_world_min"][k]=min(r["bounds_world_min"][k],p[k]);r["bounds_world_max"][k]=max(r["bounds_world_max"][k],p[k])
            if len(r["vertex_sample"])<64:r["vertex_sample"].append(v.index)
        for e in mesh.edges:
            mid=minimum[find(e.vertices[0])]
            if mid in idset:stats[mid]["edge_count"]+=1
        for f in mesh.polygons:
            if not f.vertices:continue
            mid=minimum[find(f.vertices[0])]
            if mid in idset:
                r=stats[mid];r["face_count"]+=1
                if len(r["face_sample"])<64:r["face_sample"].append(f.index)
        result={"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"stage":stage,"total_components":len(ordered),
                "offset":offset,"next_offset":offset+len(ids) if component_id is None and offset+len(ids)<len(ordered) else None,
                "components":[stats[i] for i in ids],"coverage":"connected components through mesh edges/face topology; no semantic identification or claim of floating defects"}
        if component_id is not None:
            rows=[];ordinal=0
            for v in mesh.vertices:
                if minimum[find(v.index)]!=component_id:continue
                if offset<=ordinal<offset+limit:rows.append({"vertex_index":v.index,"position_local":_vec(v.co),"position_world":_vec(target.matrix_world@v.co)})
                ordinal+=1
            result["component_vertices"]=rows;result["component_vertex_total"]=ordinal
            result["next_vertex_offset"]=offset+len(rows) if offset+len(rows)<ordinal else None
        return result
    finally:
        if ev is not None and mesh is not None:ev.to_mesh_clear()
