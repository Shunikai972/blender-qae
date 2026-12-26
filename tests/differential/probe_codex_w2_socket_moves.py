"""Reference-only actual node item move operators and stable socket links."""
import bpy,json,sys
from pathlib import Path
assert tuple(bpy.app.version)==(5,2,2) and bpy.app.build_hash.decode().startswith("d13f752e3b9c")
rows=[
("closure_input_item_move","NodeClosureOutput","input_items","active_input_index","NodeClosureInput","GeometryNodeTree"),
("closure_output_item_move","NodeClosureOutput","output_items","active_output_index","NodeClosureInput","GeometryNodeTree"),
("closure_to_list_item_move","GeometryNodeClosureToList","list_items","active_index",None,"GeometryNodeTree"),
("evaluate_closure_input_item_move","NodeEvaluateClosure","input_items","active_input_index",None,"GeometryNodeTree"),
("evaluate_closure_output_item_move","NodeEvaluateClosure","output_items","active_output_index",None,"GeometryNodeTree"),
("field_to_grid_item_move","GeometryNodeFieldToGrid","grid_items","active_index",None,"GeometryNodeTree"),
("field_to_list_item_move","GeometryNodeFieldToList","list_items","active_index",None,"GeometryNodeTree"),
("foreach_geometry_element_zone_generation_item_move","GeometryNodeForeachGeometryElementOutput","generation_items","active_generation_index","GeometryNodeForeachGeometryElementInput","GeometryNodeTree"),
("foreach_geometry_element_zone_input_item_move","GeometryNodeForeachGeometryElementOutput","input_items","active_input_index","GeometryNodeForeachGeometryElementInput","GeometryNodeTree"),
("foreach_geometry_element_zone_main_item_move","GeometryNodeForeachGeometryElementOutput","main_items","active_main_index","GeometryNodeForeachGeometryElementInput","GeometryNodeTree"),
("sample_attribute_items_item_move","ShaderNodeRaycast","sample_attribute_items","active_index",None,"ShaderNodeTree")]
area=next(a for a in bpy.context.screen.areas if a.type=="VIEW_3D");area.type="NODE_EDITOR";space=area.spaces.active;space.pin=True
region=next(r for r in area.regions if r.type=="WINDOW")
result=[]
for opid,typ,collname,activekey,pair,tt in rows:
    try:
        tree=bpy.data.node_groups.new("Items",tt);space.tree_type=tt;space.node_tree=tree
        n=tree.nodes.new(typ);nodes=[n];n.name="Main"
        if pair:
            inp=tree.nodes.new(pair);inp.name="Pair";inp.pair_with_output(n);nodes.append(inp)
        c=getattr(n,collname)
        for ty,name in [("FLOAT","First"),("INT","Middle"),("VECTOR","Last")]:
            try:c.new(ty,name)
            except RuntimeError:c.new("FLOAT",name)
        # Bind a live link to the *moved* last item; checking an untouched item
        # would not actually prove stable link identity under reordering.
        linked_socket=None
        for item in c:
            if item.name=="Middle":
                if hasattr(item,"structure_type") and "SINGLE" in item.bl_rna.properties["structure_type"].enum_items.keys():item.structure_type="SINGLE"
                if hasattr(item,"domain") and "FACE" in item.bl_rna.properties["domain"].enum_items.keys():item.domain="FACE"
        for nod in nodes:
            for i in nod.inputs:
                if i.name=="Last" and i.bl_idname=="NodeSocketVector":
                    src=tree.nodes.new("ShaderNodeCombineXYZ");src.name="LinkSource";tree.links.new(src.outputs[0],i);linked_socket=i.identifier;break
            if linked_socket:break
            for o in nod.outputs:
                if o.name=="Last" and o.bl_idname=="NodeSocketVector":
                    if typ=="GeometryNodeClosureToList":
                        dst=tree.nodes.new("GeometryNodeListLength");dst.name="LinkTarget";dest=dst.inputs["List"]
                    else:
                        dst=tree.nodes.new("ShaderNodeSeparateXYZ");dst.name="LinkTarget";dest=dst.inputs[0]
                    tree.links.new(o,dest);linked_socket=o.identifier;break
            if linked_socket:break
        active_node=nodes[1] if pair and opid in ("closure_input_item_move","foreach_geometry_element_zone_input_item_move") else n
        tree.nodes.active=active_node;active_node.select=True
        def snap():
            return dict(items=[dict(name=i.name,kind=getattr(i,"socket_type",getattr(i,"data_type",None)),domain=getattr(i,"domain",None),structure=getattr(i,"structure_type",None),identifier=getattr(i,"identifier",None)) for i in c],
                active=getattr(n,activekey),sockets={n0.name:dict(inputs=[(s.name,s.identifier,s.bl_idname) for s in n0.inputs],
                    outputs=[(s.name,s.identifier,s.bl_idname) for s in n0.outputs]) for n0 in nodes},
                links=[(l.from_node.name,l.from_socket.identifier,l.to_node.name,l.to_socket.identifier,l.is_valid) for l in tree.links])
        print(typ,[(prop.identifier,prop.type) for prop in c[0].bl_rna.properties],flush=True)
        setattr(n,activekey,len(c)-1)
        initial=snap()
        with bpy.context.temp_override(area=area,region=region):
            op=getattr(bpy.ops.node,opid);assert op.poll(),opid
            up=sorted(op(direction="UP"));after=snap()
            down=sorted(op(direction="DOWN"));restored=snap()
            boundary=sorted(op(direction="DOWN"));boundary_state=snap()
        valid=up==down==boundary==["FINISHED"] and initial==restored==boundary_state and initial["items"]!=after["items"] and initial["links"]==after["links"] and len(initial["links"])==1 and initial["links"][0][-1] and linked_socket in initial["links"][0]
        result.append(dict(id="node."+opid,node_type=typ,collection=collname,active_property=activekey,paired=pair,active_node=active_node.name,linked_socket=linked_socket,
            initial=initial,after=after,restored=restored,boundary=boundary_state,statuses=[up,down,boundary],verified=valid))
        print(opid,"PASS" if valid else "DIFF",linked_socket,flush=True)
        space.node_tree=None;bpy.data.node_groups.remove(tree)
    except Exception as e:
        print(opid,"FAILED",repr(e),flush=True);result.append(dict(id="node."+opid,error=str(e),verified=False))
        space.node_tree=None
p=Path(sys.argv[-1]);p.write_text(json.dumps(dict(blender=bpy.app.version_string,hash=bpy.app.build_hash.decode(),cases=result),indent=2),encoding="utf8")
print("REFERENCE ONLY",sum(r["verified"] for r in result),len(result),flush=True)

