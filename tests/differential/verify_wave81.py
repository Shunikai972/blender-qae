"""Compare live dirty transforms. Proportional editing is only a Grab deformation proxy."""
import json
import subprocess
from live_blender import ROOT, live, report

rust = json.loads(subprocess.check_output(
    ['cargo','run','--quiet','-p','aether_cli','--example','wave81'], cwd=ROOT))
bl = live("""
bpy.ops.wm.read_factory_settings(use_empty=True)
sc=bpy.context.scene
objects=[]
for name in ['Parent','Child','Tip','Other']:
    o=bpy.data.objects.new(name,None)
    sc.collection.objects.link(o)
    objects.append(o)
objects[1].parent=objects[0]
objects[2].parent=objects[1]
bpy.context.view_layer.update()
dirty=set()
def observe(sc,dg):
    for update in dg.updates:
        if isinstance(update.id,bpy.types.Object) and update.is_updated_transform:
            dirty.add(update.id.name)
bpy.app.handlers.depsgraph_update_post.append(observe)
passes=[]
for i,x in [(0,2),(1,-5),(3,8)]:
    dirty.clear()
    objects[i].location.x=x
    bpy.context.view_layer.update()
    dg=bpy.context.evaluated_depsgraph_get()
    passes.append([sorted(dirty),[o.evaluated_get(dg).matrix_world.translation.x for o in objects]])
bpy.app.handlers.depsgraph_update_post.remove(observe)
m=bpy.data.meshes.new("Grab")
m.from_pydata([(x,0,0) for x in (-3,-2.5,-2,0,2,2.5,3)],[],[])
o=bpy.data.objects.new("Grab",m)
sc.collection.objects.link(o)
bpy.context.view_layer.objects.active=o
o.select_set(True)
for v in m.vertices:
    v.select=abs(v.co.x)==2
bpy.ops.object.mode_set(mode='EDIT')
bpy.ops.transform.translate(value=(0,0,1),use_proportional_edit=True,
    proportional_edit_falloff='LINEAR',proportional_size=1.0)
bpy.ops.object.mode_set(mode='OBJECT')
print("RESULT:"+json.dumps([passes,[list(v.co) for v in m.vertices]]))
""")
deps=all(sorted(a)==b and x==y for (a,x),(b,y) in zip(rust[0],bl[0]))
# Blender reports update sets, not the scheduler's internal evaluation order.
deps=deps and len(bl[0])==3 and rust[0][0][0]==['Parent','Child','Tip']
grab=len(bl[1])==7 and bl[1][2][2]==1 and all(
    abs(x-y)<1e-6 for p,q in zip(rust[1],bl[1]) for x,y in zip(p,q))
report(81,{
    "dirty_transform_branches": (deps,dict(rust=rust[0],blender=bl[0])),
    "grab_linear_symmetric_deformation": (grab,dict(rust=rust[1],blender=bl[1])),
})
