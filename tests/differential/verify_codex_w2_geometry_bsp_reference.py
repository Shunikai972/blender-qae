"""Blender Exact Boolean characterization, independently of native BSP."""
import json,tempfile,pathlib,time
from codex_common import ROOT,HASH,blender
REFERENCE=r"""
import bmesh
from collections import Counter
def summarize(o):
    m=o.evaluated_get(bpy.context.evaluated_depsgraph_get()).data
    bm=bmesh.new();bm.from_mesh(m)
    inds=Counter(len(e.link_faces) for e in bm.edges)
    vals=dict(vertices=len(bm.verts),edges=len(bm.edges),faces=len(bm.faces),euler=len(bm.verts)-len(bm.edges)+len(bm.faces),
         edge_incidences=dict(inds),volume=bm.calc_volume(signed=True),area=sum(f.calc_area() for f in bm.faces))
    bm.free();return vals
def fixture(case):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    if case=='dense_closed':
        bpy.ops.mesh.primitive_uv_sphere_add(segments=16,ring_count=8)
    elif case=='open':
        bpy.ops.mesh.primitive_plane_add(size=3)
    else:bpy.ops.mesh.primitive_cube_add(size=2)
    a=bpy.context.object
    bpy.ops.mesh.primitive_cube_add(size=2,location={'overlap':(.45,.4,.25),'touching':(2.,0,0),'disjoint':(3.,0,0),'open':(.3,0,0),'dense_closed':(.45,0,0)}[case])
    b=bpy.context.object
    bpy.context.view_layer.objects.active=a
    return a,b
for case in ['overlap','touching','disjoint','open','dense_closed']:
    for op in ['UNION','INTERSECT','DIFFERENCE']:
        a,b=fixture(case);m=a.modifiers.new('Boolean','BOOLEAN');m.object=b;m.operation=op;m.solver='EXACT'
        if case=='open':m.use_hole_tolerant=True
        bpy.context.view_layer.update()
        out[case+'_'+op]=summarize(a)
"""
t=time.monotonic()
with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='w2_bsp_oracle_')as tmp:
 r=blender(pathlib.Path(tmp),REFERENCE)
d=dict(blender='5.2.2 LTS',hash=HASH,duration_seconds=time.monotonic()-t,status='QUALITY_COMPARISON',description='Real Exact Boolean reference. Open/hole-tolerant does not yet imply native equivalence.',cases=r)
(ROOT/'mapping/codex_w2_geometry_bsp_reference.json').write_text(json.dumps(d,indent=2,allow_nan=False),encoding='utf8')
for k,v in r.items():print(k,v['faces'],v['edge_incidences'],v['volume'])
