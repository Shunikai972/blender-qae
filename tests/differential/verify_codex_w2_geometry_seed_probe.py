"""Characterize Blender's face-count/symmetry divergence across explicit seeds."""
import json,tempfile,pathlib,time
from codex_common import ROOT,HASH,blender
BODY=r"""
from collections import Counter
import math
seeds=[0,1,7,23]
for name,target in [('uv_sphere',249),('concave',96),('asymmetric_xyz',255)]:
    rows=[]
    for seed in seeds:
        bpy.ops.wm.read_factory_settings(use_empty=True)
        if name=='uv_sphere': bpy.ops.mesh.primitive_uv_sphere_add(segments=32,ring_count=16)
        elif name=='concave':
            m=bpy.data.meshes.new('me');m.from_pydata([(0,0,0),(2,0,0),(2,1,0),(1,1,0),(1,2,0),(0,2,0)],[],[[0,1,2,3,4,5]]);m.update()
            o=bpy.data.objects.new('fixture',m);bpy.context.scene.collection.objects.link(o);o.select_set(True);bpy.context.view_layer.objects.active=o
        else:
            bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=3,radius=1)
            for v in bpy.context.object.data.vertices:
                x,y,z=v.co;v.co.x=x*(1.12 if x<0 else 1.0);v.co.z=z+.12*x*y
        o=bpy.context.object
        for axis in 'xyz':setattr(o.data,'use_mirror_'+axis,name=='asymmetric_xyz')
        srcp=len(o.data.vertices);srcf=len(o.data.polygons)
        tm=__import__('time').perf_counter()
        ret=bpy.ops.object.quadriflow_remesh(mode='FACES',target_faces=target,use_mesh_symmetry=name=='asymmetric_xyz',use_preserve_sharp=True,use_preserve_boundary=True,seed=seed)
        m=o.data;p=list(range(len(m.vertices)))
        def root(i):
            while p[i]!=i:p[i]=p[p[i]];i=p[i]
            return i
        for e in m.edges:
            a,b=e.vertices;p[root(a)]=root(b)
        incid=Counter(tuple(sorted((a,b))) for f in m.polygons for a,b in zip(list(f.vertices),list(f.vertices)[1:]+list(f.vertices)[:1]))
        rows.append(dict(seed=seed,requested=target,source_vertices=srcp,source_faces=srcf,result=list(ret),faces=len(m.polygons),quads=sum(len(f.vertices)==4 for f in m.polygons),euler=len(m.vertices)-len(m.edges)+len(m.polygons),components=len(set(map(root,range(len(p))))),
            non_manifold=sum(v>2 for v in incid.values()),budget_relative_error=abs(len(m.polygons)-target)/target,seconds=__import__('time').perf_counter()-tm))
    out[name]=rows
"""
t=time.monotonic()
with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='w2_seed_probe_')as tmp:
    r=blender(pathlib.Path(tmp),BODY)
d=dict(blender='5.2.2 LTS',hash=HASH,duration_seconds=time.monotonic()-t,status='QUALITY_COMPARISON',description='Blender reference characterization only; no native outputs reused or tolerance relaxed.',cases=r)
(ROOT/'mapping/codex_w2_geometry_seed_probe.json').write_text(json.dumps(d,indent=2,allow_nan=False),encoding='utf8')
for k,v in r.items():print(k,[(x['seed'],x['faces'],x['components'],x['euler'])for x in v])
