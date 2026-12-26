"""World-space adjacent-face angles for faceting/crease diagnostics.

Angle thresholds are caller-defined, not proof of unwanted creases.
Geometric normals are triangulated area-weighted face normals; this is not
evaluated shader normal maps or smooth shading appearance.
"""
import bpy,math
from mathutils import Vector

def edge_profile(obj,stage,snapshot_id,min_angle_degrees=45.0,offset=0,limit=64):
    if obj.type!="MESH" or obj.mode!="OBJECT" or stage not in ("source","evaluated"):
        raise ValueError("object-mode mesh and supported stage required")
    if type(min_angle_degrees) not in (int,float) or not math.isfinite(min_angle_degrees) or not 0<=min_angle_degrees<=180:
        raise ValueError("angle threshold outside range")
    if type(offset) is not int or offset<0 or type(limit) is not int or not 1<=limit<=128:
        raise ValueError("invalid page")
    ev=None;mesh=obj.data;target=obj
    try:
        if stage=="evaluated":
            ev=obj.evaluated_get(bpy.context.evaluated_depsgraph_get());target=ev;mesh=ev.to_mesh(preserve_all_data_layers=True,depsgraph=bpy.context.evaluated_depsgraph_get())
        if mesh is None:raise ValueError("mesh unavailable")
        if len(mesh.vertices)>300000 or len(mesh.edges)>600000 or len(mesh.loops)>1000000:
            raise ValueError("edge profile budget exceeded")
        coords=[target.matrix_world@v.co for v in mesh.vertices]
        if any(not all(math.isfinite(x) for x in p) for p in coords):raise ValueError("nonfinite coordinate")
        normals=[Vector((0,0,0)) for _ in mesh.polygons]
        mesh.calc_loop_triangles()
        for t in mesh.loop_triangles:
            a,b,c=(coords[i] for i in t.vertices)
            normals[t.polygon_index]+=(b-a).cross(c-a)
        uses=[[] for _ in mesh.edges]
        for f in mesh.polygons:
            for j in range(f.loop_total):
                a=f.vertices[j];b=f.vertices[(j+1)%f.loop_total]
                uses[mesh.loops[f.loop_start+j].edge_index].append((f.index,a,b))
        rows=[];count=0;skips=0;max_angle=0.;twos=0
        sharp=mesh.attributes.get("sharp_edge");seam=mesh.attributes.get(".uv_seam")
        for e,inc in zip(mesh.edges,uses):
            if len(inc)!=2:continue
            twos+=1
            ia,a,b=inc[0];ib,c,d=inc[1]
            n1,n2=normals[ia],normals[ib];edge=coords[b]-coords[a]
            if n1.length_squared<=1e-24 or n2.length_squared<=1e-24 or edge.length_squared<=1e-24:
                skips+=1;continue
            n1=n1.normalized();n2=n2.normalized();dot=max(-1.,min(1.,n1.dot(n2)));angle=math.degrees(math.acos(dot))
            max_angle=max(max_angle,angle)
            if angle<min_angle_degrees:continue
            winding_conflict=(a,b)==(c,d)
            if offset<=count<offset+limit:
                f1,f2=mesh.polygons[ia],mesh.polygons[ib]
                signed=None if winding_conflict else math.degrees(math.atan2(edge.normalized().dot(n1.cross(n2)),dot))
                rows.append({"edge_index":e.index,"element_id":f"{snapshot_id}:{obj.session_uid}:{stage}:edge:{e.index}",
                             "vertex_indices":list(e.vertices),"face_indices":[ia,ib],"angle_degrees":angle,
                             "oriented_angle_degrees":signed,"length_world":float(edge.length),
                             "midpoint_world":list(.5*(coords[a]+coords[b])),
                             "face_normals_world":[list(n1),list(n2)],"same_winding_conflict":winding_conflict,
                             "face_smooth":[bool(f1.use_smooth),bool(f2.use_smooth)],
                             "material_indices":[int(f1.material_index),int(f2.material_index)],
                             "sharp_attribute":bool(sharp.data[e.index].value) if sharp is not None and sharp.domain=="EDGE" else None,
                             "uv_seam_attribute":bool(seam.data[e.index].value) if seam is not None and seam.domain=="EDGE" else None})
            count+=1
        return {"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"stage":stage,"two_face_edges":twos,"skipped_degenerate_edges":skips,
                "threshold_degrees":min_angle_degrees,"max_angle_degrees":max_angle,"matching_edge_count":count,"offset":offset,
                "next_offset":offset+len(rows) if offset+len(rows)<count else None,"edges":rows,
                "coverage":"adjacent geometric face-normal angles; oriented sign follows first face edge direction, not automatic concave/convex semantic; not smooth/normal-map appearance"}
    finally:
        if ev is not None and mesh is not None:ev.to_mesh_clear()
