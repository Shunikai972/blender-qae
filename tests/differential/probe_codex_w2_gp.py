"""Blender 5.2 GP duplicate_move reference probe, synthetic curve data only."""
import bpy, json
from pathlib import Path
assert tuple(bpy.app.version)==(5,2,2) and bpy.app.build_hash.decode().startswith("d13f752e3b9c")
print("GP DATA registries",[x for x in dir(bpy.data) if "grease" in x],flush=True)
d=bpy.data.grease_pencils_v3.new("Fixture") if hasattr(bpy.data,"grease_pencils_v3") else bpy.data.grease_pencils.new("Fixture")
o=bpy.data.objects.new("Fixture",d);bpy.context.scene.collection.objects.link(o)
for x in bpy.context.selected_objects:x.select_set(False)
o.select_set(True);bpy.context.view_layer.objects.active=o
m=bpy.data.materials.new("Material");bpy.data.materials.create_gpencil_data(m);d.materials.append(m)
layer=d.layers.new("Layer",set_active=True);drawing=layer.frames.new(1).drawing
drawing.add_strokes([3,3,2]);print("DRAW",[x for x in dir(drawing) if "attribute" in x or "stroke" in x],flush=True)
for i,s in enumerate(drawing.strokes):
    print("STROKE",i,[x for x in dir(s) if not x.startswith("_")],flush=True)
    s.cyclic=i==1
    for j,p in enumerate(s.points):
        p.position=(i*4.0,j*.5,0.0); p.radius=.125; p.opacity=.5
        p.vertex_color=(.25,.5,.75,1)
    if hasattr(s,"select"):s.select=i in [0,2]
print("POINT",[x for x in dir(drawing.strokes[0].points[0]) if not x.startswith("_")],flush=True)
print("DUP",[(p.identifier,p.type) for p in bpy.ops.grease_pencil.duplicate_move.get_rna_type().properties],flush=True)
bpy.ops.object.mode_set(mode="EDIT")
bpy.context.scene.tool_settings.gpencil_selectmode_edit="STROKE"
def snap():
    return [dict(points=[list(p.position) for p in s.points],radii=[p.radius for p in s.points],opacities=[p.opacity for p in s.points],
        colors=[list(p.vertex_color) for p in s.points],cyclic=s.cyclic,material_index=s.material_index,
        selected=s.select if hasattr(s,"select") else None) for s in drawing.strokes]
print("INITIAL",json.dumps(snap()),flush=True)
print("POLL",bpy.ops.grease_pencil.duplicate_move.poll(),flush=True)
print("RESULT",bpy.ops.grease_pencil.duplicate_move(GREASE_PENCIL_OT_duplicate={},TRANSFORM_OT_translate={"value":(1.,2.,3.)}),flush=True)
print("FINAL",json.dumps(snap()),flush=True)

