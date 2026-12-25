"""Blender PBVH Dyntopo positive context: real undo initialization and flood-fill."""
import json,tempfile,pathlib,subprocess,sys,os,time,math
from codex_common import ROOT,HASH,blender
REFERENCE=r"""
import time
def extract(o):return dict(p=[list(v.co) for v in o.data.vertices],f=[list(f.vertices) for f in o.data.polygons])
for resolution in [4,8,12]:
    bpy.ops.wm.read_factory_settings(use_empty=True);bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=2,radius=1)
    o=bpy.context.object;src=extract(o)
    bpy.ops.ed.undo_push()
    bpy.ops.object.mode_set(mode='SCULPT')
    a=bpy.ops.sculpt.dynamic_topology_toggle()
    sc=bpy.context.scene.tool_settings.sculpt;sc.detail_type_method='CONSTANT';sc.constant_detail_resolution=resolution
    tm=time.perf_counter();b=bpy.ops.sculpt.detail_flood_fill();elapsed=time.perf_counter()-tm;dy=o.use_dynamic_topology_sculpting
    bpy.ops.object.mode_set(mode='OBJECT')
    assert 'FINISHED'in a and 'FINISHED'in b and dy
    out['resolution'+str(resolution)]=dict(source=src,reference=dict(extract(o),seconds=elapsed),resolution=resolution,toggle=list(a),flood=list(b))
"""
METRICS=r"""
from mathutils import Vector
from mathutils.bvhtree import BVHTree
from collections import Counter
import math
def stats(data):
    p=list(map(Vector,data['p']));f=data['f'];parents=list(range(len(p)))
    edges=Counter();lengths=[];area=vol=0.;samples=list(p);tri=[];ar=[]
    def root(i):
        while parents[i]!=i:parents[i]=parents[parents[i]];i=parents[i]
        return i
    for face in f:
        le=[]
        for a,b in zip(face,face[1:]+face[:1]):
            e=tuple(sorted((a,b)));edges[e]+=1;parents[root(a)]=root(b);le.append((p[a]-p[b]).length)
        ar.append(max(le)/min(le)if min(le)>0 else 1e30)
        for j in range(1,len(face)-1):
            t=(face[0],face[j],face[j+1]);tri.append(t);a,b,c=[p[i]for i in t]
            area+=(b-a).cross(c-a).length*.5;vol+=a.dot(b.cross(c))/6.;samples.append((a+b+c)/3)
    for a,b in edges:lengths.append((p[a]-p[b]).length);samples.append((p[a]+p[b])*.5)
    lens=sorted(lengths);m=dict(vertices=len(p),triangles=sum(len(v)==3 for v in f),faces=len(f),euler=len(p)-len(edges)+len(f),components=len(set(map(root,range(len(p))))),
        bad_incidences=sum(v!=2 for v in edges.values()),area=area,volume=abs(vol),signed_volume=vol,edge_min=min(lens),edge_max=max(lens),edge_mean=sum(lens)/len(lens),
        edge_p95=lens[math.ceil(.95*len(lens))-1],aspect_mean=sum(ar)/len(ar),aspect_max=max(ar))
    return m,samples,BVHTree.FromPolygons(p,tri,all_triangles=True)
def sd(a,b):return max(b[2].find_nearest(p)[3]for p in a[1])
for k,r in json.loads((D/'results.json').read_text()).items():
    s=stats(r['source']);o=dict(source=s[0],resolution=r['resolution'],reference_steps=[r['toggle'],r['flood']])
    for n in ('native','reference'):
       if 'error' in r[n]:o[n]=r[n];continue
       a=stats(r[n]);a[0]['seconds']=r[n]['seconds'];a[0]['distance_to_source']=sd(a,s);a[0]['distance_from_source']=sd(s,a)
       if 'splits'in r[n]:a[0]['splits']=r[n]['splits'];a[0]['collapses']=r[n]['collapses']
       o[n]=a[0]
    out[k]=o
"""
def main():
 t=time.monotonic()
 with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='w2_dyntopo_')as tmp:
    d=pathlib.Path(tmp);ref=blender(d,REFERENCE);p=d/'cases.txt';lines=[]
    for name,r in ref.items():
        m=r['source'];lines.append(f"{name} {r['resolution']} {len(m['p'])} {len(m['f'])}")
        lines.extend(' '.join(map(str,v))for v in m['p']);lines.extend(f"{len(f)} "+' '.join(map(str,f))for f in m['f'])
    p.write_text('\n'.join(lines))
    if '--hold-link'in sys.argv:input('Reference ready. Enter to build.')
    subprocess.run(['cargo','build','--profile','test','--offline','--target-dir','target/codex_w2_geometry','-p','aether_sculpt','--example','codex_w2_detail_constant'],cwd=ROOT,check=True)
    a=json.loads(subprocess.check_output([ROOT/'target/codex_w2_geometry/debug/examples'/('codex_w2_detail_constant'+('.exe' if os.name=='nt' else '')),p],cwd=ROOT,text=True,encoding='utf8'))
    for k in ref:ref[k]['native']=a[k]
    (d/'results.json').write_text(json.dumps(ref));rows=blender(d,METRICS)
 cases={}
 for k,m in rows.items():
    a,b,s=m['native'],m['reference'],m['source'];issues=[];bad=[]
    res=m['resolution'];target=1/res
    if 'error'in a:bad.append(a['error'])
    else:
        for n,r in [('native',a),('Blender',b)]:
            if r['faces']!=r['triangles']or r['euler']!=s['euler']or r['components']!=s['components']or r['bad_incidences']!=0 or r['signed_volume']<=0:bad.append(n+': topology or orientation')
            if max(r['distance_to_source'],r['distance_from_source'])>target:issues.append(n+': sampled surface deviation exceeds requested max edge')
            if abs(r['area']-s['area'])/s['area']>0.02:issues.append(n+': area deviation exceeds 2%')
            if r['edge_max']>target+1e-6:issues.append(n+': max edge exceeds requested detail')
    status='FAILED' if bad else 'PARTIAL' if issues else 'QUALITY_COMPARISON'
    cases[k]=dict(status=status,issues=bad+issues,requested_max_edge=target,requested_min_edge=target*.4,metrics=m,limitations='Different adaptive schedulers; real constant-detail source resolution and object scale. Not PBVH identity.')
 d=dict(blender='5.2.2 LTS',hash=HASH,duration_seconds=time.monotonic()-t,prior_context_failure='Blender exited 3221225477 without undo_push; documented earlier. This run uses the actual undo initialization from existing W108 workflow.',cases=cases)
 (ROOT/'mapping/codex_w2_geometry_dyntopo.json').write_text(json.dumps(d,indent=2,allow_nan=False),encoding='utf8')
 print({k:(r['status'],r['issues']) for k,r in cases.items()});return int(any(r['status']=='FAILED'for r in cases.values()))
if __name__=='__main__':sys.exit(main())
