"""Check Bézier samples and an evaluated Repeat zone in Blender."""
import json
import subprocess
from live_blender import ROOT, live, report

rust = json.loads(subprocess.check_output(
    ['cargo','run','--quiet','-p','aether_nodes','--example','wave80'], cwd=ROOT))
bl = live("""
bpy.ops.wm.read_factory_settings(use_empty=True)
sc=bpy.context.scene
c=bpy.data.curves.new("C","CURVE")
c.dimensions="3D"
c.resolution_u=4
s=c.splines.new("BEZIER")
s.bezier_points.add(1)
s.resolution_u=4
for i,p in enumerate(s.bezier_points):
    p.handle_left_type=p.handle_right_type="FREE"
    p.co=(i,0,0)
    p.handle_left=p.handle_right=p.co
s.bezier_points[0].handle_right=(0,2,0)
obj=bpy.data.objects.new("Curve",c)
sc.collection.objects.link(obj)
def sample(obj):
    ev=obj.evaluated_get(bpy.context.evaluated_depsgraph_get())
    me=ev.to_mesh()
    points=[list(v.co) for v in me.vertices]
    ev.to_mesh_clear()
    return points
curve=sample(obj)
m=bpy.data.meshes.new("Line")
m.from_pydata([(0,0,0),(1,0,0)],[],[])
o=bpy.data.objects.new("Line",m)
sc.collection.objects.link(o)
ng=bpy.data.node_groups.new("Repeat","GeometryNodeTree")
ng.interface.new_socket(name="Geometry",in_out="INPUT",socket_type="NodeSocketGeometry")
ng.interface.new_socket(name="Geometry",in_out="OUTPUT",socket_type="NodeSocketGeometry")
gi=ng.nodes.new("NodeGroupInput")
go=ng.nodes.new("NodeGroupOutput")
a=ng.nodes.new("GeometryNodeRepeatInput")
b=ng.nodes.new("GeometryNodeRepeatOutput")
a.pair_with_output(b)
if not b.repeat_items:
    b.repeat_items.new("GEOMETRY","Geometry")
a.inputs["Iterations"].default_value=3
tr=ng.nodes.new("GeometryNodeTransform")
tr.inputs["Translation"].default_value=(1,2,0)
for start,end in ((gi,a),(a,tr),(tr,b),(b,go)):
    ng.links.new(start.outputs["Geometry"],end.inputs["Geometry"])
o.modifiers.new("Repeat","NODES").node_group=ng
print("RESULT:"+json.dumps([curve,sample(o)]))
""")
checks={}
for name,expected,a,b in zip(['bezier_free','repeat_transform'],[5,2],rust,bl):
    ok=len(a)==len(b)==expected and all(abs(x-y)<1e-5 for p,q in zip(a,b) for x,y in zip(p,q))
    checks[name]=(ok,dict(rust=a,blender=b))
report(80,checks)
