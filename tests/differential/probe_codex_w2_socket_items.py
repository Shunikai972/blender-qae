"""Blender actual socket item context inventory for 11 item_move IDs."""
import bpy
assert tuple(bpy.app.version)==(5,2,2) and bpy.app.build_hash.decode().startswith("d13f752e3b9c")
rows=[
("NodeClosureInput","GeometryNodeTree"),
("NodeClosureOutput","GeometryNodeTree"),
("GeometryNodeClosureToList","GeometryNodeTree"),
("NodeEvaluateClosure","GeometryNodeTree"),
("GeometryNodeFieldToGrid","GeometryNodeTree"),
("GeometryNodeFieldToList","GeometryNodeTree"),
("GeometryNodeForeachGeometryElementOutput","GeometryNodeTree"),
("ShaderNodeRaycast","ShaderNodeTree")]
for ty,tt in rows:
    tree=bpy.data.node_groups.new("Items",tt)
    try:
        n=tree.nodes.new(ty)
        props=[(p.identifier,p.type,p.is_readonly) for p in n.bl_rna.properties if ("item" in p.identifier or "active_" in p.identifier or "socket" in p.identifier)]
        print("TYPE",ty,props,flush=True)
        for key,tp,_ in props:
            if tp=="COLLECTION":
                c=getattr(n,key)
                f=getattr(c,"new",None)
                if f:
                    print("COLL",key,len(c),f.__doc__,flush=True)
                    if len(c):
                        item=c[0]
                        print("FIELDS",[(p.identifier,p.type,p.is_readonly) for p in item.bl_rna.properties],flush=True)
    except Exception as e:print("ERROR",ty,repr(e),flush=True)
    bpy.data.node_groups.remove(tree)

