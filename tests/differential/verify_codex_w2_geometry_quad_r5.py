"""Real Blender vs native AETHER surfaces. Output is a quality comparison, never index parity."""
import json, tempfile, subprocess, time, sys, os, math
from pathlib import Path
from codex_common import ROOT, HASH, blender
CASES={"cube":96,"icosphere":180,"uv_sphere":249,"torus":240,"suzanne":450,"cylinder":221,"open_grid":175,
       "concave":96,"dense_ico":256,"two_components":186,"asymmetric_xyz":255,"uv_weights":121}
REFERENCE=r"""
import math,time
def blender_memory():
    try:
        # Windows PROCESS_MEMORY_COUNTERS; high-water for this shared reference process.
        import ctypes as c
        from ctypes import wintypes as w
        class Memory(c.Structure):
            _fields_=[('cb',w.DWORD),('faults',w.DWORD)]+[(s,c.c_size_t) for s in ('peak','working','qpp','qp','qnpp','qnp','page','peakpage')]
        m=Memory();m.cb=c.sizeof(m)
        current=c.windll.kernel32.GetCurrentProcess;current.restype=w.HANDLE
        query=c.windll.psapi.GetProcessMemoryInfo;query.argtypes=[w.HANDLE,c.POINTER(Memory),w.DWORD];query.restype=w.BOOL
        return int(m.peak) if query(current(),c.byref(m),m.cb) else None
    except Exception:return None
def extract(o):
    m=o.data
    d={'p':[list(v.co) for v in m.vertices],'f':[list(f.vertices) for f in m.polygons]}
    if name=='uv_weights':
        d['uv_layers']=[dict(name=uv.name,face_corner_uvs=[[list(uv.data[j].uv) for j in f.loop_indices] for f in m.polygons]) for uv in m.uv_layers]
        d['vertex_groups']=[dict(name=g.name,weights=[[v.index,gg.weight] for v in m.vertices for gg in v.groups if gg.group==g.index]) for g in o.vertex_groups]
    return d
def custom(p,f):
    m=bpy.data.meshes.new('me');m.from_pydata(p,[],f);m.update()
    o=bpy.data.objects.new('fixture',m);bpy.context.scene.collection.objects.link(o);o.select_set(True);bpy.context.view_layer.objects.active=o;return o
for name,target in CASES.items():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    if name=='cube': bpy.ops.mesh.primitive_cube_add()
    elif name in ['icosphere','dense_ico','two_components','asymmetric_xyz']:
        bpy.ops.mesh.primitive_ico_sphere_add(subdivisions=4 if name=='dense_ico' else 3,radius=1)
        if name=='two_components':
            m=bpy.context.object.data; p=[list(v.co) for v in m.vertices];f=[list(f.vertices) for f in m.polygons];n=len(p)
            bpy.ops.object.delete();custom(p+[[x+3.1,y,z] for x,y,z in p],f+[[n+i for i in v] for v in f])
        if name=='asymmetric_xyz':
            for v in bpy.context.object.data.vertices:
                x,y,z=v.co;v.co.x=x*(1.12 if x<0 else 1.0);v.co.z=z+.12*x*y
    elif name=='uv_sphere': bpy.ops.mesh.primitive_uv_sphere_add(segments=32,ring_count=16)
    elif name=='torus': bpy.ops.mesh.primitive_torus_add(major_segments=48,minor_segments=16,major_radius=1.5,minor_radius=.5)
    elif name=='cylinder': bpy.ops.mesh.primitive_cylinder_add(vertices=40)
    elif name=='suzanne': bpy.ops.mesh.primitive_monkey_add()
    elif name=='concave': custom([(0,0,0),(2,0,0),(2,1,0),(1,1,0),(1,2,0),(0,2,0)],[[0,1,2,3,4,5]])
    else: bpy.ops.mesh.primitive_grid_add(x_subdivisions=17,y_subdivisions=14)
    o=bpy.context.object
    if name=='uv_weights':
        g=o.vertex_groups.new(name="SkinX")
        for v in o.data.vertices:g.add([v.index],(v.co.x+1)*.5,'REPLACE')
        for k in range(2):
            lay=o.data.uv_layers.new(name="Affine"+str(k))
            for j,l in enumerate(o.data.loops):
                p=o.data.vertices[l.vertex_index].co;lay.data[j].uv=((p.x+1)*.5+k,(p.y+1)*.5)
    s=extract(o);s['target']=target;s['sym']=[name=='asymmetric_xyz']*3
    for ax,v in zip('xyz',s['sym']):setattr(o.data,'use_mirror_'+ax,v)
    params=dict(mode='FACES',target_faces=target,use_mesh_symmetry=any(s['sym']),use_preserve_sharp=True,use_preserve_boundary=True,preserve_attributes=(name=='uv_weights'),seed=0)
    # Blender's exec takes FACES; its UI "check" converts edge/ratio before invoking exec.
    if name=='dense_ico': s['ratio']=target/len(s['f'])
    if name=='cube':s['length']=.5
    tm=time.perf_counter()
    try:
        ret=bpy.ops.object.quadriflow_remesh(**params);r=extract(o)
        if 'FINISHED' not in ret or (r['f']==s['f'] and r['p']==s['p']):r={'error':'Blender refusal/no mesh change: '+str(ret)}
    except Exception as e:r={'error':str(e)}
    r['seconds']=time.perf_counter()-tm;r['process_peak_bytes']=blender_memory();out[name]=dict(source=s,reference=r,parameters=params)
"""
METRICS=r"""
import math
from mathutils import Vector
from mathutils.bvhtree import BVHTree
from mathutils.kdtree import KDTree
from collections import Counter
def evaluate(d):
    p=list(map(Vector,d['p']));f=d['f'];edges=Counter();asp=[];tri=[];s=list(p);area=vol=0.; norm=[];center=[]; tri_source=[]
    parent=list(range(len(p)))
    def root(a):
        while parent[a]!=a:parent[a]=parent[parent[a]];a=parent[a]
        return a
    for fi,v in enumerate(f):
        lengths=[];c=sum((p[i] for i in v),Vector())/len(v);n=Vector()
        for a,b in zip(v,v[1:]+v[:1]):
            e=tuple(sorted((a,b)));edges[e]+=1;lengths.append((p[b]-p[a]).length);parent[root(a)]=root(b);n+=(p[a]-c).cross(p[b]-c)
        if len(v)==4:asp.append(max(lengths)/min(lengths) if min(lengths)>0 else 1e30)
        center.append(c);norm.append(n.normalized());s.append(c)
        # Ear triangulation of concave reference fixtures, not a triangle fan.
        from mathutils.geometry import tessellate_polygon
        for a,b,h in tessellate_polygon([[p[i] for i in v]]):
            a,b,h=v[a],v[b],v[h];tri.append((a,b,h));tri_source.append(fi)
            x,y,z=p[a],p[b],p[h];area+=(y-x).cross(z-x).length*.5;vol+=x.dot(y.cross(z))/6;s.append((x+y+z)/3)
    s.extend((p[a]+p[b])*.5 for a,b in edges)
    asp.sort(); counts=Counter(map(len,f));nv=len(p)
    met=dict(vertices=nv,faces=len(f),quads=counts[4],triangles=counts[3],ngons=sum(v for k,v in counts.items() if k>4),area=area,volume=abs(vol),signed_volume=vol,
        euler=nv-len(edges)+len(f),components=len(set(map(root,range(nv)))),boundary_edges=sum(v==1 for v in edges.values()),nonmanifold_over_two=sum(v>2 for v in edges.values()),
        aspect_mean=sum(asp)/len(asp) if asp else None,aspect_max=max(asp,default=None),aspect_p95=asp[math.ceil(.95*len(asp))-1] if asp else None)
    return met,s,BVHTree.FromPolygons(p,tri,all_triangles=True),norm,center,tri_source
def dist(a,b):return max(b[2].find_nearest(p)[3] for p in a[1])
def reflect(d):
    tree=KDTree(len(d['p']))
    for i,p in enumerate(d['p']):tree.insert(p,i)
    tree.balance();return [max(tree.find([(-x if j==axis else x) for j,x in enumerate(p)])[2] for p in d['p']) for axis in range(3)]
for name,d in json.loads((D/'results.json').read_text()).items():
    s=evaluate(d['source']); vals={'source':s[0]};state={}
    for k in ['rust','reference']:
        r=d[k]
        if 'error' in r: vals[k]=r;continue
        row=evaluate(r);state[k]=row;m=row[0];m['seconds']=r['seconds'];m['process_peak_bytes']=r.get('process_peak_bytes');m['hausdorff_to_source']=dist(row,s);m['hausdorff_from_source']=dist(s,row)
        m['estimated_reversed_faces']=sum(n.dot(s[3][s[5][s[2].find_nearest(c)[2]]])<0. for n,c in zip(row[3],row[4]))
        if any(d['source']['sym']):m['mirror_distance_xyz']=reflect(r)
        if 'singularities' in r:m['field_singularities']=r['singularities']
        if r.get('post_validation_error'):m['post_validation_error']=r['post_validation_error']
        if name=='uv_weights':
            m['uv_names']=[u['name'] for u in r.get('uv_layers',[])];m['group_names']=[g['name'] for g in r.get('vertex_groups',[])]
            m['uv_affine_error']={u['name']:max(abs(z-((r['p'][i][a]+1)*.5+(int(u['name'][-1]) if a==0 else 0))) for fi,f in enumerate(r['f']) for j,i in enumerate(f) for a,z in enumerate(u['face_corner_uvs'][fi][j])) for u in r.get('uv_layers',[]) if u['name'].startswith('Affine')}
            for g in r.get('vertex_groups',[]):
                if g['name']=='SkinX':
                    w=dict(g['weights']);m['skin_affine_error']=max(abs(w.get(i,0)-(p[0]+1)*.5) for i,p in enumerate(r['p']))
        vals[k]=m
    if len(state)==2:vals['hausdorff_between_results']=max(dist(state['rust'],state['reference']),dist(state['reference'],state['rust']))
    out[name]=vals
"""
def measure(d,p,exe,cases):
    data={}
    for name,val in cases.items():
        import threading
        p.write_text(json.dumps({name:val['source']}))
        process=subprocess.Popen([str(exe),str(p)],cwd=ROOT,stdout=subprocess.PIPE,text=True,encoding='utf8')
        peak=[None];done=threading.Event()
        def monitor():
            try:
                import psutil
                proc=psutil.Process(process.pid)
                while not done.is_set():
                    info=proc.memory_info();peak[0]=max(peak[0] or 0,getattr(info,'peak_wset',info.rss));done.wait(.002)
            except (ImportError,OSError):pass
            except Exception:pass # Process can finish before the first OS sample.
        th=threading.Thread(target=monitor);th.start()
        try:payload,_=process.communicate()
        finally:done.set();th.join()
        if process.returncode:raise RuntimeError(f'{name}: native process returned {process.returncode}')
        res=json.loads(payload)[name];res['process_peak_bytes']=peak[0];data[name]=res
    assert data.keys()==cases.keys()
    for k,v in cases.items():v['rust']=data[k]
    (d/'results.json').write_text(json.dumps(cases));return blender(d,METRICS)
def run():
    t=time.monotonic()
    with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='w2_quad_') as tmp:
        d=Path(tmp);cases=blender(d,'CASES='+repr(CASES)+'\n'+REFERENCE)
        p=d/'cases.json';p.write_text(json.dumps({k:v['source'] for k,v in cases.items()}))
        exe=ROOT/'target/codex_w2_geometry/debug/examples'/('codex_quad_advanced.exe' if os.name=='nt' else 'codex_quad_advanced')
        import hashlib
        previous={}
        if '--compare-existing' in sys.argv:
            old=ROOT/'target/codex_quad/debug/examples'/exe.name
            previous_sha=hashlib.sha256(old.read_bytes()).hexdigest()
            previous=measure(d,p,old,cases)
        else: previous_sha=None
        if '--hold-link' in sys.argv: input('Reference ready. Press Enter to start the native build: ')
        subprocess.run(['cargo','build','--profile','test','--offline','--quiet','-p','aether_geometry','--target-dir','target/codex_w2_geometry','--example','codex_quad_advanced'],cwd=ROOT,check=True)
        binary_sha=hashlib.sha256(exe.read_bytes()).hexdigest()
        metrics=measure(d,p,exe,cases)
    rows={}
    for name,r in metrics.items():
        a,b,s=r['rust'],r['reference'],r['source'];parameters=cases[name]['parameters']
        partial=[];bad=[]
        if 'error' in a:bad.append(a['error'])
        if a.get('post_validation_error'):bad.append(a['post_validation_error'])
        if 'error' in b:partial.append(b['error'])
        for k,result in [('rust',a),('reference',b)]:
            if 'error' in result:continue
            for key,ok in [('Euler',result['euler']==s['euler']),('components',result['components']==s['components']),('all_quads',result['quads']==result['faces']),('manifold',result['nonmanifold_over_two']==0)]:
                if not ok:(bad if k=='rust' else partial).append(k+': '+key)
            if result['estimated_reversed_faces']>0:partial.append(k+': opposing nearest-source normals')
            result['target_delta']=result['faces']-CASES[name]
            if abs(result['target_delta'])/CASES[name]>0.10:partial.append(k+': more than 10% from requested face count')
        if a.get('mirror_distance_xyz') and max(a['mirror_distance_xyz'])>1e-6:bad.append('native symmetry')
        if name=='uv_weights' and 'error' not in a:
            if set(a['uv_affine_error'])!={'Affine0','Affine1'} or max(a['uv_affine_error'].values(),default=1)>1e-6 or a.get('skin_affine_error',1)>1e-6:bad.append('native affine UV/skin')
        delta={k:abs(a[k]-b[k]) for k in ['faces','area','volume','euler','aspect_mean','aspect_p95','aspect_max','hausdorff_to_source','hausdorff_from_source'] if isinstance(a.get(k),(float,int)) and isinstance(b.get(k),(float,int))}
        relative={k:(v/abs(b[k]) if b[k]!=0 else (0 if v==0 else None)) for k,v in delta.items()}
        status='FAILED' if bad else 'PARTIAL' if partial else 'QUALITY_COMPARISON'
        rows[name]=dict(function='quad_remesh_advanced / bpy.ops.object.quadriflow_remesh',blender='5.2.2 LTS',hash=HASH,parameters=parameters,requested_faces=CASES[name],
          comparison='QUALITY_COMPARISON',status=status,issues=bad+partial,absolute_errors_by_metric=delta,relative_errors_by_metric=relative,max_absolute_error=max(delta.values(),default=None),
          max_relative_error=max((v for v in relative.values() if v is not None),default=None),tolerances={'Euler/components/quad and non-manifold counts':0,'native affine attributes and symmetry':1e-6,'continuous shape metrics':'report only; no equality claim'},measurements=r)
        if name in previous:
            prev=previous[name]['rust']
            rows[name]['paired_previous_rust']=prev
            rows[name]['native_delta_from_previous']={key:(a[key]-prev[key]) for key in ['faces','aspect_max','aspect_p95','aspect_mean','hausdorff_to_source','hausdorff_from_source','estimated_reversed_faces','area','volume','seconds'] if isinstance(a.get(key),(int,float)) and isinstance(prev.get(key),(int,float))}
    totals={st:sum(r['status']==st for r in rows.values()) for st in ['QUALITY_COMPARISON','PARTIAL','FAILED']}
    report=dict(native_executable_sha256=binary_sha,paired_previous_native_executable_sha256=previous_sha,blender='5.2.2 LTS',hash=HASH,duration_seconds=time.monotonic()-t,status='PARTIAL',totals=totals,notes=['Nearest-surface normal disagreement is diagnostic; thin sheets may have equally near faces.','Distances sample vertices, edges, face and triangle centres, not continuous upper bounds.','Memory = native per-fixture process working-set peak when observable; Blender high-water across all fixtures in one process, not per-case allocator usage. Signed volume is not a physical enclosure for open surfaces.','FACES is passed explicitly to reference including when matching native ratio / edge-length conversion.'],cases=rows)
    destination=ROOT/'mapping/codex_w2_geometry_quad_r5.json'
    if destination.exists():
        saved=json.loads(destination.read_text(encoding='utf8')).get('revision_evidence')
        if saved:report['revision_evidence']=saved # historical A/B artifact, not a result of this invocation
    destination.write_text(json.dumps(report,indent=2,allow_nan=False)+'\n',encoding='utf8')
    print(totals,flush=True);return int(totals['FAILED']>0)
if __name__=='__main__':sys.exit(run())
