"""Localized read-only topology/degeneracy report in an official Blender snapshot.
Boundary is separately counted and only flagged for an explicit closed-surface goal.
World-unit thresholds are caller supplied, not universal aesthetic thresholds.
"""
import bpy,math
from collections import Counter

def topology_report(obj,stage,snapshot_id,expect_closed=False,edge_epsilon=1e-8,area_epsilon=1e-12,offset=0,limit=64):
    if obj.type!="MESH" or obj.mode!="OBJECT" or stage not in ("source","evaluated"):
        raise ValueError("object-mode mesh and supported stage required")
    if type(expect_closed) is not bool or type(offset) is not int or offset<0 or type(limit) is not int or not 1<=limit<=256:
        raise ValueError("invalid paging or closed flag")
    if any(type(x) not in (int,float) or not math.isfinite(x) or x<0 for x in (edge_epsilon,area_epsilon)):
        raise ValueError("nonnegative finite thresholds required")
    ev=None;mesh=obj.data;target=obj
    try:
        if stage=="evaluated":
            dg=bpy.context.evaluated_depsgraph_get();ev=obj.evaluated_get(dg);target=ev
            mesh=ev.to_mesh(preserve_all_data_layers=True,depsgraph=dg)
        if mesh is None:raise ValueError("mesh unavailable")
        nv,ne,nf=len(mesh.vertices),len(mesh.edges),len(mesh.polygons)
        if nv>500000 or ne>1000000 or nf>500000 or len(mesh.loops)>2000000:
            raise ValueError("topology scan budget exceeded")
        coords=[target.matrix_world@v.co for v in mesh.vertices]
        if any(not all(math.isfinite(x) for x in p) for p in coords):raise ValueError("nonfinite coordinate")
        incident=[[] for _ in mesh.edges]
        used=bytearray(nv);counts=Counter();issues=[];total=0
        scope=f"{snapshot_id}:{obj.session_uid}:{stage}"
        def add(kind,domain,i,**kw):
            nonlocal total
            counts[kind]+=1
            if offset<=total<offset+limit:
                issues.append({"kind":kind,"domain":domain,"index":i,"element_id":f"{scope}:{domain}:{i}",**kw})
            total+=1
        for e in mesh.edges:
            for v in e.vertices:used[v]=1
            length=float((coords[e.vertices[0]]-coords[e.vertices[1]]).length)
            if length<=edge_epsilon:add("degenerate_edge","edge",e.index,vertices=list(e.vertices),length_world=length)
        for f in mesh.polygons:
            ids=list(f.vertices)
            if len(set(ids))!=len(ids):add("repeated_face_vertex","face",f.index,vertex_count=len(ids))
            for j in range(len(ids)):
                used[ids[j]]=1
                li=f.loop_start+j;ei=mesh.loops[li].edge_index
                a,b=ids[j],ids[(j+1)%len(ids)]
                incident[ei].append((f.index,1 if a<b else -1))
        boundary=0;manifold=0;loose=0;nonmanifold=0;winding=0
        for e,uses in zip(mesh.edges,incident):
            info={"vertices":list(e.vertices),"face_count":len(uses),"face_sample":[x[0] for x in uses[:8]]}
            if not uses:
                loose+=1;add("loose_edge","edge",e.index,**info)
            elif len(uses)==1:
                boundary+=1
                if expect_closed:add("boundary_edge_expected_closed","edge",e.index,**info)
            elif len(uses)>2:
                nonmanifold+=1;add("nonmanifold_edge","edge",e.index,**info)
            else:
                manifold+=1
                if uses[0][1]==uses[1][1]:
                    winding+=1;add("shared_edge_same_winding","edge",e.index,**info)
        for i,v in enumerate(used):
            if not v:add("loose_vertex","vertex",i,position_world=list(coords[i]))
        mesh.calc_loop_triangles()
        areas=[0.0]*nf
        for t in mesh.loop_triangles:
            a,b,c=(coords[i] for i in t.vertices)
            areas[t.polygon_index]+=.5*float((b-a).cross(c-a).length)
        for f,area in zip(mesh.polygons,areas):
            if area<=area_epsilon:add("degenerate_face_area","face",f.index,area_world_squared=area,material_index=f.material_index)
        return {"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"stage":stage,"expect_closed":expect_closed,
                "vertex_count":nv,"edge_count":ne,"face_count":nf,"boundary_edge_count":boundary,"loose_edge_count":loose,
                "two_face_edge_count":manifold,"nonmanifold_edge_count":nonmanifold,"same_winding_edge_count":winding,
                "edge_epsilon_world":edge_epsilon,"area_epsilon_world_squared":area_epsilon,"issue_count":total,"counts":dict(counts),
                "offset":offset,"next_offset":offset+len(issues) if offset+len(issues)<total else None,"issues":issues,
                "coverage":"edge incidence and winding consistency, world edge length and tessellated face area; not closed-component orientation, self intersection or design intent"}
    finally:
        if ev is not None and mesh is not None:ev.to_mesh_clear()
