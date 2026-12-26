"""Localized material assignment and directly referenced UV coverage audit.

No shader evaluation. Texture data is never loaded here. Empty slots may be
intentional. Node groups and indirect coordinate graphs remain explicit unknowns.
"""
import bpy
from collections import Counter,deque

def _graph(mat,uv_names,active_uv):
    if mat is None:return {"material":None,"findings":["empty_material_slot"],"image_nodes":[]}
    tree=mat.node_tree
    if tree is None:return {"material":mat.name,"material_uid":mat.session_uid,"findings":["no_node_tree"],"image_nodes":[]}
    if len(tree.nodes)>10000 or len(tree.links)>30000:
        return {"material":mat.name,"material_uid":mat.session_uid,"findings":["node_budget_exceeded"],"image_nodes":[]}
    active=[n for n in tree.nodes if n.bl_idname=="ShaderNodeOutputMaterial" and n.is_active_output]
    incoming={}
    for l in tree.links:
        if bool(l.is_valid) and not bool(getattr(l,"is_muted",False)):
            incoming.setdefault(l.to_node.name,[]).append(l.from_node)
    seen=set();q=deque(active)
    while q and len(seen)<10000:
        n=q.popleft()
        if n.name in seen:continue
        seen.add(n.name)
        if n.type!="GROUP":
            q.extend(v for v in incoming.get(n.name,[]) if v.name not in seen)
    findings=[]
    if not active:findings.append("no_active_material_output")
    if active and not any(s.is_linked for n in active for s in n.inputs if s.name in ("Surface","Volume","Displacement")):
        findings.append("active_material_output_unlinked")
    rows=[];image_count=0;bad_nodes=0;unknown=0;examples=[]
    groups=[n.name for n in tree.nodes if n.name in seen and n.type=="GROUP"]
    for n in tree.nodes:
        if n.bl_idname!="ShaderNodeTexImage":continue
        image_count+=1
        relevant=n.name in seen
        vector=n.inputs.get("Vector");uv=None;coordinate="unsupported_projection"
        if n.projection=="FLAT":
            if vector is not None and not vector.is_linked:
                uv=active_uv;coordinate="default_active_uv"
            elif vector is not None and len(vector.links)==1:
                link=vector.links[0];up=link.from_node
                if up.bl_idname=="ShaderNodeUVMap":
                    uv=up.uv_map or active_uv;coordinate="explicit_uv"
                elif up.bl_idname=="ShaderNodeTexCoord" and link.from_socket.identifier=="UV":
                    uv=active_uv;coordinate="active_uv_output"
                else:coordinate="indirect_or_non_uv"
        node_findings=[]
        if n.image is None:node_findings.append("image_unassigned")
        if coordinate in ("default_active_uv","explicit_uv","active_uv_output") and (uv is None or uv not in uv_names):
            node_findings.append("referenced_uv_missing")
        if coordinate in ("indirect_or_non_uv","unsupported_projection"):unknown+=1
        if relevant and node_findings:
            bad_nodes+=1
            if len(examples)<32:examples.append({"node":n.name,"findings":node_findings})
        if len(rows)<64:
            rows.append({"node":n.name,"upstream_of_active_output_candidate":relevant,"coordinate_mode":coordinate,
                         "uv_layer":uv,"image_name":n.image.name if n.image else None,
                         "image_source":n.image.source if n.image else None,
                         "findings":node_findings})
    return {"material":mat.name,"material_uid":mat.session_uid,"findings":findings,
            "upstream_group_boundaries":groups[:32],"upstream_group_count":len(groups),
            "image_node_count":image_count,"image_nodes":rows,"image_nodes_truncated":image_count>len(rows),
            "upstream_image_issue_count":bad_nodes,"upstream_image_issue_examples":examples,"coordinate_unknown_count":unknown}

def material_audit(obj,stage,snapshot_id,limit=64):
    if obj.type!="MESH" or obj.mode!="OBJECT" or stage not in ("source","evaluated"):raise ValueError("object-mode mesh and supported stage required")
    if type(limit) is not int or not 1<=limit<=128:raise ValueError("invalid result limit")
    dg=bpy.context.evaluated_depsgraph_get();ev=None;mesh=obj.data
    try:
        if stage=="evaluated":
            ev=obj.evaluated_get(dg);mesh=ev.to_mesh(preserve_all_data_layers=True,depsgraph=dg)
            if mesh is None:raise ValueError("mesh unavailable")
            materials=list(mesh.materials)
        else:
            materials=[s.material for s in obj.material_slots]
        if len(mesh.polygons)>500000 or len(materials)>2048:raise ValueError("material audit budget exceeded")
        uv_names={u.name for u in mesh.uv_layers}
        active=next((u.name for u in mesh.uv_layers if u.active_render),None)
        counts=Counter();examples={};invalid=[];empty=[];invalid_total=empty_total=0
        for f in mesh.polygons:
            i=int(f.material_index);counts[i]+=1
            if len(examples.setdefault(i,[]))<8:examples[i].append(f.index)
            if i>=len(materials):
                if not materials:
                    empty_total+=1
                    if len(empty)<limit:empty.append(f.index)
                else:
                    invalid_total+=1
                    if len(invalid)<limit:invalid.append(f.index)
            elif materials[i] is None:
                empty_total+=1
                if len(empty)<limit:empty.append(f.index)
        slots=[];problem_slots=0;impacted=0;skipped_graphs=0;nodes_seen=0;links_seen=0
        for i in sorted(counts):
            if i>=len(materials):continue
            mat=materials[i];tree=mat.node_tree if mat is not None else None
            if tree is not None and (len(tree.nodes)>10000 or len(tree.links)>30000 or nodes_seen+len(tree.nodes)>30000 or links_seen+len(tree.links)>100000):
                skipped_graphs+=1
                summary={"material":mat.name,"material_uid":mat.session_uid,"findings":[],"graph_unavailable":"budget_exceeded"}
            else:
                if tree is not None:nodes_seen+=len(tree.nodes);links_seen+=len(tree.links)
                summary=_graph(mat,uv_names,active)
            flags=bool(summary["findings"]) or summary.get("upstream_image_issue_count",0)>0
            if flags:
                problem_slots+=1;impacted+=counts[i]
            if len(slots)<limit:
                slots.append({"slot":i,"face_count":counts[i],"face_sample":examples[i],
                              "face_sample_scope":f"{snapshot_id}:{obj.session_uid}:{stage}:face",
                              "material_graph":summary})
        return {"snapshot_id":snapshot_id,"object_uid":obj.session_uid,"stage":stage,"total_faces":len(mesh.polygons),
                "uv_layers":sorted(uv_names),"active_render_uv":active,"used_material_slots":len(counts),
                "slot_count":len(materials),"slot_reports":slots,"slot_reports_truncated":sum(i<len(materials) for i in counts)>len(slots),
                "faces_without_material_count":empty_total,"faces_without_material_sample":empty,
                "invalid_material_index_count":invalid_total,"invalid_material_index_sample":invalid,
                "graph_slots_skipped_budget":skipped_graphs,"slots_with_findings":problem_slots,"faces_in_slots_with_findings":impacted,
                "coverage":"face assignments and conservative upstream image-node/UV references only, not evaluated shader use, actual texture load status or quality"}
    finally:
        if ev is not None and mesh is not None:ev.to_mesh_clear()
