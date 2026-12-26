"""Independent Blender numeric edit operator probes (no viewport update/picking)."""
import bpy,bmesh,json,sys
from pathlib import Path
assert tuple(bpy.app.version)==(5,2,2) and bpy.app.build_hash.decode().startswith("d13f752e3b9c")
case=sys.argv[-2];out=Path(sys.argv[-1])
bpy.ops.wm.read_factory_settings(use_empty=True)
if case in ("loopcut","loopcut_slide","bisect"):
    p=[(x,y,0) for y in range(3) for x in range(4)]
    f=[(i,i+1,i+5,i+4) for y in range(2) for x in range(3) for i in [4*y+x]]
else:
    p=[(x,y,0.) for y in [0.,1.,2.] for x in [0.,1.,3.]]
    f=[(i,i+1,i+4,i+3) for y in range(2) for x in range(2) for i in [3*y+x]]
m=bpy.data.meshes.new("Mesh");m.from_pydata(p,[],f);m.update()
o=bpy.data.objects.new("Grid",m);bpy.context.scene.collection.objects.link(o);o.select_set(True);bpy.context.view_layer.objects.active=o
bpy.context.tool_settings.mesh_select_mode=(case=="vert_slide",case!="vert_slide",False)
bpy.ops.ed.undo_push()
bpy.ops.object.mode_set(mode="EDIT")
bm=bmesh.from_edit_mesh(m);bm.verts.ensure_lookup_table();bm.edges.ensure_lookup_table();bm.verts.index_update();bm.edges.index_update()
for v in bm.verts:v.select_set(False)
for ed in bm.edges:ed.select_set(False)
for face in bm.faces:face.select_set(False)
if case=="bisect":
    for v in bm.verts:v.select_set(True)
    for ed in bm.edges:ed.select_set(True)
    for face in bm.faces:face.select_set(True)
elif case=="vert_slide":
    bm.verts[4].select_set(True);bm.select_history.add(bm.verts[4])
elif case.startswith("edge_slide"):
    for ed in bm.edges:
        if all(v.co.x==1. for v in ed.verts):ed.select_set(True);bm.select_history.add(ed)
seed=next((x.index for x in bm.edges if set(v.index for v in x.verts)=={0,4}),None) if case in ("loopcut","loopcut_slide") else None
bmesh.update_edit_mesh(m)
area=next(a for a in bpy.context.window.screen.areas if a.type=="VIEW_3D");region=next(r for r in area.regions if r.type=="WINDOW")
with bpy.context.temp_override(area=area,region=region):
    if case=="loopcut":
        ret=bpy.ops.mesh.loopcut(number_cuts=2,object_index=0,edge_index=seed)
    elif case=="loopcut_slide":
        ret=bpy.ops.mesh.loopcut_slide(MESH_OT_loopcut={"number_cuts":2,"object_index":0,"edge_index":seed},TRANSFORM_OT_edge_slide={"value":0.0})
    elif case=="bisect":ret=bpy.ops.mesh.bisect(plane_co=(.47,0,0),plane_no=(1,0,0),threshold=1e-6,use_fill=False,clear_inner=False,clear_outer=False)
    elif case=="vert_slide":ret=bpy.ops.transform.vert_slide(value=.25,use_even=False,flipped=False,use_clamp=True,correct_uv=False)
    else:
        value,even,flip={"edge_slide_positive":(.25,False,False),"edge_slide_negative":(-.5,False,False),"edge_slide_even":(.25,True,False),"edge_slide_even_flipped":(.25,True,True)}[case]
        ret=bpy.ops.transform.edge_slide(value=value,use_even=even,flipped=flip,use_clamp=True,correct_uv=False)
bpy.ops.object.mode_set(mode="OBJECT")
out.write_text(json.dumps(dict(id=case,status=sorted(ret),source=dict(p=p,f=f),seed=seed,
  final={"p":[list(v.co)for v in m.vertices],"f":[list(x.vertices)for x in m.polygons],
    "selected_vertices":[list(v.co)for v in m.vertices if v.select],
    "selected_edges":[[list(m.vertices[i].co)for i in e.vertices]for e in m.edges if e.select]})),encoding="utf8")
print(case,ret,len(m.vertices),len(m.polygons),flush=True)

