"""Compare distinct remeshers, with the same input vertices, face budget and metric code."""
import tempfile, json
from pathlib import Path
from codex_common import ROOT, blender, native, finish
REF="""
def extract(o):
    return {'p':[list(v.co) for v in o.data.vertices],'f':[list(f.vertices) for f in o.data.polygons]}
for name,target in [('cube',216),('icosphere',960),('torus',768)]:
    bpy.ops.wm.read_factory_settings(use_empty=True)
    if name=='cube': bpy.ops.mesh.primitive_cube_add(size=2)
    if name=='icosphere': bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=2,radius=1)
    if name=='torus': bpy.ops.mesh.primitive_torus_add(major_segments=16,minor_segments=12,major_radius=1.5,minor_radius=.5)
    o=bpy.context.object
    src=extract(o)
    src['target']=target
    result=bpy.ops.object.quadriflow_remesh(mode='FACES',target_faces=target,use_mesh_symmetry=False,use_preserve_sharp=True,use_preserve_boundary=True,seed=0)
    assert 'FINISHED' in result and len(o.data.polygons)!=len(src['f'])
    out[name]=dict(source=src,reference=extract(o))
"""
METRICS="""
from mathutils import Vector
from mathutils.bvhtree import BVHTree
from collections import Counter
import math
def surface(data):
    p=list(map(Vector,data['p']))
    faces=data['f']
    assert p and faces and all(math.isfinite(x) for v in p for x in v)
    edges=Counter()
    aspect=[]
    area=volume=0.
    samples=list(p)
    triangles=[]
    for f in faces:
        lengths=[]
        for a,b in zip(f,f[1:]+f[:1]):
            edges[tuple(sorted((a,b)))]+=1
            lengths.append((p[a]-p[b]).length)
        assert min(lengths)>0
        if len(f)==4: aspect.append(max(lengths)/min(lengths))
        for j in range(1,len(f)-1):
            t=(f[0],f[j],f[j+1])
            triangles.append(t)
            a,b,c=[p[i] for i in t]
            area+=(b-a).cross(c-a).length*.5
            volume+=a.dot(b.cross(c))/6
            samples.append((a+b+c)/3)
    samples.extend((p[a]+p[b])*.5 for a,b in edges)
    attrs=dict(vertices=len(p),faces=len(faces),edges=len(edges),quads=len(aspect),area=area,volume=abs(volume),
        non_manifold=sum(v!=2 for v in edges.values()),euler=len(p)-len(edges)+len(faces),
        mean_aspect=sum(aspect)/len(aspect) if aspect else None,max_aspect=max(aspect,default=None),samples=len(samples))
    return attrs,samples,BVHTree.FromPolygons(p,triangles,all_triangles=True)
def distance(x,y):
    return max(max(b[2].find_nearest(p)[3] for p in a[1]) for a,b in [(x,y),(y,x)])
for key,data in json.loads((D/'results.json').read_text()).items():
    source=surface(data['source'])
    rust=surface(data['rust'])
    ref=surface(data['reference'])
    target=data['source']['target']
    for case in (rust,ref):
        case[0]['sampled_hausdorff_to_source']=distance(case,source)
        case[0]['target_delta']=case[0]['faces']-target
    delta={k:abs(rust[0][k]-ref[0][k]) for k in ('area','volume','faces','mean_aspect','max_aspect','non_manifold')}
    out[key]=dict(target=target,source=source[0],rust=rust[0],blender=ref[0],absolute_delta=delta,
        sampled_hausdorff_between_results=distance(rust,ref))
"""
with tempfile.TemporaryDirectory(dir=ROOT/'tests') as tmp:
    d=Path(tmp)
    data=blender(d,REF)
    path=d/'cases.json'
    path.write_text(json.dumps({k:v['source'] for k,v in data.items()}))
    meshes=native("geometry","quad_remesh",path)
    assert data.keys()==meshes.keys()
    for k,m in meshes.items():
        data[k]['rust']=m
    (d/'results.json').write_text(json.dumps(data))
    rows=blender(d,METRICS)
    assert rows.keys()==data.keys()
    for row in rows.values():
        a,b,s=row['rust'],row['blender'],row['source']
        # Only the topology invariants are gating. Metric deltas are measurements, not equality tests.
        row['pass']=(a['non_manifold']==b['non_manifold']==s['non_manifold']==0
            and a['euler']==b['euler']==s['euler'] and a['quads']==a['faces']>0
            and min(a['area'],b['area'],a['volume'],b['volume'])>0)
    finish('quad_remesh',rows)
