"""Blender 5.2.2 -> native Rust -> Blender -> native Rust, no global targets or cached fixtures."""
import argparse
import json
import math
import os
from pathlib import Path
import subprocess
import tempfile
import time

ROOT=Path(__file__).resolve().parents[2]
BLENDER=os.environ.get("AETHER_BLENDER",r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
TARGET="target/codex_alembic_vdb"
KEYS=["poly_open","poly_loop","bezier_open","bezier_loop","nurbs_open","nurbs_loop"]
COORDS=[[0,0,0],[-1000000,4,0],[1000000,2,3],[-1,-1,-1],[16,18,18],
        [146,150,155],[4096,4096,4096],[4095,4096,4096],[-8190,2,3],[2,1,1],[9,9,9]]
HEAD="""
import sys,json,bpy,openvdb as v
from pathlib import Path
D=Path(__file__).parent
assert bpy.app.version[:3]==(5,2,2) and bpy.app.build_hash==b'd13f752e3b9c'
Q=json.loads((D/'request.json').read_text())
def sample(g):
    a=g.getAccessor()
    def probe(p):
        val,active=a.probeValue(tuple(p));return [val if isinstance(val,tuple) else [val],active]
    o=list(g.transform.indexToWorld((0,0,0)))
    m=[[t-u for t,u in zip(g.transform.indexToWorld(tuple(int(i==j) for j in range(3))),o)]+[0] for i in range(3)]+[o+[1]]
    return dict(background=g.background if isinstance(g.background,tuple) else [g.background],transform=m,samples=[probe(p) for p in Q['coords']],leaves=g.leafCount(),metadata=g['artist'])
"""
SOURCE="""
out={}
matrix=[[.25,.125,0,0],[-.25,1.5,0,0],[0,0,.5,0],[2.,-3.,5.,1.]]
grids=[v.FloatGrid(.125),v.Vec3SGrid((1.,2.,3.))]
for i,g in enumerate(grids):
    name=['density','velocity'][i];g.name=name;g['artist']='AETHER-522';g.transform=v.createLinearTransform(matrix)
    val=4.1273 if not i else (3.0037,-4.1191,5.2513)
    off=-2.25 if not i else (-1.25,2.25,-3.25)
    a=g.getAccessor()
    for p in [(-1000000,4,0),(1000000,2,3),(-1,-1,-1)]:a.setValueOn(p,val)
    a.setValueOff((2,1,1),off)
    for p,sz,on,x in [((16,16,16),8,True,val),((128,128,128),128,False,off),((4096,4096,4096),4096,True,val),((-8192,0,0),4096,False,off)]:
        g.fill(p,tuple(k+sz-1 for k in p),x,on)
    g.prune(0. if not i else (0.,0.,0.))
v.write(str(D/'source.vdb'),grids=grids)
for g in v.readAll(str(D/'source.vdb'))[0]:out[g.name]=sample(g)
for g in grids:g.saveFloatAsHalf=True
v.write(str(D/'half.vdb'),grids=grids)
for g in v.readAll(str(D/'half.vdb'))[0]:out['half_'+g.name]=sample(g)
typed=[]
for ty,name,bg,on,off in [(v.Int32Grid,'group_id',-17,16777217,33),(v.Int64Grid,'persistent_id',2**53+17,2**60+3,-2**61+1),(v.BoolGrid,'occupied',True,False,True)]:
    g=ty(bg);g.name=name;g.transform=v.createLinearTransform(matrix);a=g.getAccessor()
    a.setValueOn((-1000000,4,0),on);a.setValueOff((2,1,1),off);g.fill((16,16,16),(23,23,23),on,True);g.fill((128,128,128),(255,255,255),off,False)
    typed.append(g)
v.write(str(D/'typed.vdb'),grids=typed)
for g in v.readAll(str(D/'typed.vdb'))[0]:
    a=g.getAccessor();out[g.name]=dict(background=g.background,transform=matrix,samples=[a.probeValue(tuple(p)) for p in Q['coords']],leaves=g.leafCount())
for name in Q['archives']:
    bpy.ops.wm.read_factory_settings(use_empty=True)
    typ=name.split('_')[0].upper();cy=name.endswith('loop')
    c=bpy.data.curves.new('Controls','CURVE');c.dimensions='3D';s=c.splines.new(typ)
    points=s.bezier_points if typ=='BEZIER' else s.points
    points.add(4)
    for i,p in enumerate(points):
        xyz=(i,i%2,i*.125)
        if typ=='BEZIER':
            p.co=xyz;p.handle_left=(i-.25,i%2-.25,i*.125);p.handle_right=(i+.375,i%2+.5,i*.125)
        else:p.co=xyz+(1.+i*.25 if typ=='NURBS' else 1.,)
    s.use_cyclic_u=cy
    if typ=='NURBS':s.order_u=3
    o=bpy.data.objects.new('Controls',c);bpy.context.collection.objects.link(o)
    bpy.context.scene.render.fps=24
    bpy.ops.wm.alembic_export(filepath=str(D/(name+'.abc')),start=1,end=1,as_background_job=False)
    if typ=='BEZIER':
        packed=[]
        for i,p in enumerate(points):
            packed.append(list(p.co))
            if cy or i<len(points)-1:packed.extend([list(p.handle_right),list(points[(i+1)%len(points)].handle_left)])
    else: packed=[list(p.co[:3]) for p in points]
    ty,ba={'POLY':(1,0),'BEZIER':(0,1),'NURBS':(2,2)}[typ]
    out[name]=dict(basis=[ty,int(cy),ba,ba],counts=[len(packed)],orders=[s.order_u] if typ=='NURBS' else [],knots=[],weights=[p.co[3] for p in points] if typ=='NURBS' else [],points=packed)
bpy.ops.wm.read_factory_settings(use_empty=True)
def object_(name,data=None,parent=None):
    o=bpy.data.objects.new(name,data);bpy.context.collection.objects.link(o);o.parent=parent;return o
root=object_('Root');mid=object_('Offset',parent=root);mid.location.z=1.5
mesh=bpy.data.meshes.new('MarkerShape');mesh.from_pydata([(0,0,0),(1,0,0),(0,1,0)],[],[(0,1,2)]);mesh.update()
leaf=object_('Marker',mesh,mid);leaf.location.y=1
for f,value in enumerate([0,0,2,2],1):
    root.location.x=value;root.keyframe_insert(data_path='location',frame=f)
bpy.context.scene.render.fps=24
bpy.ops.wm.alembic_export(filepath=str(D/'hier.abc'),start=1,end=4,as_background_job=False)
world=[]
for f in range(1,5):
    bpy.context.scene.frame_set(f);world.append(list(leaf.matrix_world.translation))
out['hier_world']=world
out['hier_tracks']={'/Root':[[x,0,0] for x in [0,0,2,2]],'/Root/Offset':[[0,0,1.5]],'/Root/Offset/Marker':[[0,1,0]]}
bpy.ops.wm.read_factory_settings(use_empty=True)
m=bpy.data.meshes.new('Patch');m.from_pydata([(0,0,0),(1,0,0),(1,1,0),(0,1,0)],[],[(0,1,2),(0,2,3)]);m.update()
o=bpy.data.objects.new('Patch',m);bpy.context.collection.objects.link(o)
uvs=[(0,0),(1,0),(1,1),(.25,.5),(1,1),(0,1)]
for name,off in [('UVMap',0),('Detail',.125)]:
    u=m.uv_layers.new(name=name)
    for i,(x,y) in enumerate(uvs):u.data[i].uv=(x+off,y-off)
m.uv_layers.active_index=0
colors=[(1,0,0,1),(0,1,0,1),(0,0,1,1),(0,1,1,1),(1,0,1,1),(1,1,0,1)]
c=m.color_attributes.new(name='Tint',type='BYTE_COLOR',domain='CORNER')
for e,col in zip(c.data,colors):e.color=col
for n,sub in [('panel',False),('cage',True)]:
    if sub:o.modifiers.new('Cage','SUBSURF')
    bpy.ops.wm.alembic_export(filepath=str(D/(n+'.abc')),start=1,end=1,as_background_job=False,subdiv_schema=sub,apply_subdiv=False,uvs=True,vcolors=True)
    out[n]=dict(subd=sub,vertices=[list(v.co) for v in m.vertices],faces=[list(f.vertices) for f in m.polygons],
            UVMap=[list(e.uv) for e in m.uv_layers['UVMap'].data],Detail=[list(e.uv) for e in m.uv_layers['Detail'].data],Tint=colors)
o.modifiers.clear()
o.shape_key_add(name='Basis');key=o.shape_key_add(name='Peak');key.data[2].co.z+=.75
expected=[]
for f,value in enumerate([0,0,1,1],1):
    key.value=value;key.keyframe_insert(data_path='value',frame=f)
for f in range(1,5):
    bpy.context.scene.frame_set(f);geom=o.evaluated_get(bpy.context.evaluated_depsgraph_get()).data
    expected.append([list(v.co) for v in geom.vertices])
out['held']=expected
bpy.ops.wm.alembic_export(filepath=str(D/'held.abc'),start=1,end=4,as_background_job=False,uvs=True,vcolors=True)
bpy.ops.wm.read_factory_settings(use_empty=True)
fixture=Path.cwd()/'upstream/blender/tests/files/alembic/compare/point_attributes.abc'
bpy.ops.wm.alembic_import(filepath=str(fixture),as_background_job=False);o=next(o for o in bpy.context.scene.objects if o.type=='POINTCLOUD')
true_frames=[]
for f in range(3):
    bpy.context.scene.frame_set(f);pc=o.evaluated_get(bpy.context.evaluated_depsgraph_get()).data;feat={}
    for attr in pc.attributes:
        if attr.name.startswith('.'):continue
        feat[attr.name]=[list(x.vector) if hasattr(x,'vector') else list(x.color) if hasattr(x,'color') else x.value for x in attr.data]
    true_frames.append(feat)
out['official_points']=true_frames
(D/'source.json').write_text(json.dumps(out))
"""
REOPEN="""
out={}
if (D/'typed-rust.vdb').exists():
    for g in v.readAll(str(D/'typed-rust.vdb'))[0]:
        a=g.getAccessor();o=list(g.transform.indexToWorld((0,0,0)))
        m=[[t-u for t,u in zip(g.transform.indexToWorld(tuple(int(i==j) for j in range(3))),o)]+[0] for i in range(3)]+[o+[1]]
        out[g.name]=dict(background=g.background,transform=m,samples=[a.probeValue(tuple(p)) for p in Q['coords']],leaves=g.leafCount())
for mode in ('raw','zip','mask','zipmask'):
    grids=v.readAll(str(D/(mode+'.vdb')))[0]
    for g in grids:out[mode+'_'+g.name]=sample(g)
    if mode=='zipmask':v.write(str(D/'again.vdb'),grids=grids)
for name in Q['archives']:
    for label in ('','-rust'):
        bpy.ops.wm.read_factory_settings(use_empty=True)
        bpy.ops.wm.alembic_import(filepath=str(D/(name+label+'.abc')),as_background_job=False)
        o=next(o for o in bpy.context.scene.objects if o.type in ('CURVE','CURVES'))
        data=o.evaluated_get(bpy.context.evaluated_depsgraph_get()).data
        if o.type=='CURVES':
            geo={'positions':[list(p.position) for p in data.points],'counts':[len(c.points) for c in data.curves]}
            for att in ('curve_type','cyclic','nurbs_weight','nurbs_order','handle_left','handle_right'):
                attr=data.attributes.get(att)
                if attr:
                    geo[att]=[list(x.vector) if hasattr(x,'vector') else x.value for x in attr.data]
        else:
            geo={'splines':[dict(t=s.type,cyclic=s.use_cyclic_u,order=s.order_u,
                  co=[list(p.co) for p in (s.bezier_points if s.type=='BEZIER' else s.points)],
                  handles=[[list(p.handle_left),list(p.handle_right)] for p in s.bezier_points]) for s in data.splines]}
        out[name+label]=geo
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.wm.alembic_import(filepath=str(D/'hier-rust.abc'),as_background_job=False)
o=bpy.data.objects['Marker'];world=[]
for f in range(1,5):
    bpy.context.scene.frame_set(f);world.append(list(o.evaluated_get(bpy.context.evaluated_depsgraph_get()).matrix_world.translation))
out['hier_world']=world;out['hier_parent']=[o.parent.name,o.parent.parent.name]
bpy.ops.wm.alembic_export(filepath=str(D/'hier-again.abc'),start=1,end=4,as_background_job=False)
for n in ('panel','cage'):
    for suff in ('','-rust'):
        bpy.ops.wm.read_factory_settings(use_empty=True)
        bpy.ops.wm.alembic_import(filepath=str(D/(n+suff+'.abc')),as_background_job=False)
        o=next(o for o in bpy.context.scene.objects if o.type=='MESH');m=o.data
        res=dict(vertices=[list(v.co) for v in m.vertices],faces=[list(f.vertices) for f in m.polygons])
        for u in m.uv_layers:res[u.name]=[list(e.uv) for e in u.data]
        for c in m.color_attributes:res[c.name]=[list(e.color) for e in c.data]
        out[n+suff]=res
        if n=='panel' and suff=='-rust':
            bpy.ops.wm.alembic_export(filepath=str(D/'panel-again.abc'),start=1,end=1,as_background_job=False,uvs=True,vcolors=True)
for n in ('variable','points'):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    bpy.ops.wm.alembic_import(filepath=str(D/(n+'-rust.abc')),as_background_job=False)
    o=next(o for o in bpy.context.scene.objects if o.type!='EMPTY')
    samples=[]
    for f in range(1,4 if n=='variable' else 3):
        bpy.context.scene.frame_set(f);m=o.evaluated_get(bpy.context.evaluated_depsgraph_get()).data
        if n=='variable':
            samples.append([len(c.points) for c in m.curves] if o.type=='CURVES' else [len(s.points) for s in m.splines])
        else:samples.append([list(p.co) for p in (m.points if o.type=='POINTCLOUD' else m.vertices)])
    out[n]=samples
(D/'reopen.json').write_text(json.dumps(out))
"""
def blender(d,code):
    p=d/'blender_probe.py';p.write_text(HEAD+code,encoding='utf-8')
    subprocess.run([BLENDER,'--background','--factory-startup','--python-exit-code','1','--python',str(p)],cwd=ROOT,check=True)
def delta(a,b):
    if isinstance(a,dict) and isinstance(b,dict) and a.keys()==b.keys():return max((delta(a[k],b[k]) for k in a),default=0.)
    if isinstance(a,list) and isinstance(b,list) and len(a)==len(b):return max((delta(i,j) for i,j in zip(a,b)),default=0.)
    if type(a) is bool or type(b) is bool:return 0. if type(a)==type(b) and a==b else math.inf
    if isinstance(a,(int,float)) and isinstance(b,(int,float)):return abs(a-b)
    return 0. if a==b else math.inf
def relative(a,b):
    if isinstance(a,dict) and isinstance(b,dict) and a.keys()==b.keys():values=[relative(a[k],b[k]) for k in a]
    elif isinstance(a,list) and isinstance(b,list) and len(a)==len(b):values=[relative(i,j) for i,j in zip(a,b)]
    elif type(a) in (float,int) and type(b) in (float,int):return abs(a-b)/abs(a) if a else (0. if b==0 else None)
    else:return None
    vals=[v for v in values if v is not None];return max(vals) if vals else None
def main():
    parser=argparse.ArgumentParser();parser.add_argument('--no-build',action='store_true');opt=parser.parse_args()
    if not opt.no_build:
        subprocess.run(['cargo','build','--jobs','2','--target-dir',TARGET,'-p','aether_io','--example','codex_volumes'],cwd=ROOT,check=True)
    exe=ROOT/TARGET/'debug/examples'/('codex_volumes.exe' if os.name=='nt' else 'codex_volumes')
    cases=[];timings={}
    def timed(label,fn,*a,**kw):
        t=time.perf_counter()
        try:return fn(*a,**kw)
        finally:timings[label]=time.perf_counter()-t
    def case(key,f,params,comparison,ref,native,limit=''):
        err=delta(ref,native) if ref is not None else math.inf
        unknown=ref is None and native is None
        cases.append(dict(blender_version='5.2.2 LTS',build_hash='d13f752e3b9c',case_id=key,feature=f,parameters=params,random_seed=None,comparison_type=comparison,
               blender_values=ref,rust_values=native,max_abs_error=err if math.isfinite(err) else None,max_rel_error=relative(ref,native),tolerance=1e-6,
               status='NOT_TESTED' if unknown else (('EXACT_MATCH' if err==0 else 'NUMERICAL_MATCH') if err<=1e-6 else 'FAILED'),limitations=('Both importers omit this property; no observable comparison. ' if unknown else '')+limit))
    with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='codex_volumes_') as td:
        d=Path(td);(d/'request.json').write_text(json.dumps(dict(coords=COORDS,archives=KEYS)))
        timed('blender_fixture_seconds',blender,d,SOURCE)
        timed('native_read_write_seconds',subprocess.run,[str(exe),str(d)],check=True)
        timed('blender_reopen_reexport_seconds',blender,d,REOPEN)
        timed('native_second_read_write_seconds',subprocess.run,[str(exe),str(d)],check=True)
        ref=json.loads((d/'source.json').read_text());nat=json.loads((d/'rust.json').read_text());bpyout=json.loads((d/'reopen.json').read_text())
        # Blender's bundled official Alembic SDK also reads properties that bpy does not expose.
        import re
        sdk=ROOT/'upstream/blender/lib/windows_x64';abcls=sdk/'alembic/bin/abcls.exe'
        env={**os.environ,'PATH':str(sdk/'imath/bin')+os.pathsep+os.environ.get('PATH','')}
        def sdk_values(file,prop,idx):
            cmd=[str(abcls),'-av',str(d/file)+'/'+prop+'/'+str(idx)]
            src=subprocess.check_output(cmd,cwd=ROOT,env=env,encoding='utf8')
            src=re.sub(r'\x1b\[[0-9;]*m','',src)
            def value(t):
                if t.lower() in ('true','false'):return int(t.lower()=='true')
                return float(t) if any(c in t for c in '.eE') else int(t)
            return [value(tok) for line in src.splitlines() for tok in re.split(r'[\s,]+',line.strip()) if tok]
        sdk_cases=[
            ('mass','panel-rust.abc','Patch/PatchShape/.geom/.arbGeomParams/mass',0,[.125,.5,2.,4.]),
            ('int32','panel-rust.abc','Patch/PatchShape/.geom/.arbGeomParams/group_id',0,[23,16777217,14,-99]),
            ('bool','panel-rust.abc','Patch/PatchShape/.geom/.arbGeomParams/enabled',0,[1,0,1,0]),
            ('vec3','panel-rust.abc','Patch/PatchShape/.geom/.arbGeomParams/wind',0,[3.,-2.,-1.]*4),
            ('vec2','panel-rust.abc','Patch/PatchShape/.geom/.arbGeomParams/flow2',0,[.25,.5]*4),
            ('normals','panel-rust.abc','Patch/PatchShape/.geom/N',0,[0.,1.,0.]*6),
            ('velocities','panel-rust.abc','Patch/PatchShape/.geom/.velocities',0,[1.,3.,-2.]*4),
            ('nurbs_knots','rational-rust.abc','Arc/ArcShape/.geom/.knots',0,[0,0,0,.25,.875,1,1,1]),
            ('nurbs_weights','rational-rust.abc','Arc/ArcShape/.geom/w',0,[.25,1,2,3,1]),
            ('point_ids_0','points-rust.abc','Dust/DustShape/.geom/.pointIds',0,[23,2**54+17]),
            ('point_ids_1','points-rust.abc','Dust/DustShape/.geom/.pointIds',1,[2**54+17,23,117])]
        for k,file,prop,idx,spec in sdk_cases:
            case('sdk_'+k,k,{'archive':file,'property':prop,'sample':idx},
                 'bundled Alembic C++ reader abcls -> compare native writer input',sdk_values(file,prop,idx),spec,
                 'Independent Alembic SDK, not a bpy attribute visibility test.')
        case('variable_spline_count','changing split of five points',{'frames':[1,2,3]},'Rust to Blender',bpyout['variable'],[[5],[2,3],[3,2]])
        pts=[[0,0,0],[1,1,.5],[1,3,1]]
        case('points_variable','positions of animated point cloud',{'frames':[1,2]},'Rust to Blender',bpyout['points'],[pts[:2],pts])
        for n in ('panel','cage'):
            for k in ('subd','vertices','faces','UVMap','Detail','Tint'):
                params={'schema':n,'attribute':k,'corners':6,'vertices':4}
                for label in ('','-rust'):
                    case(n+label+'_'+k,'native GeomParam/shape decoding',params,'Blender to Rust' if not label else 'native writer -> native index',ref[n][k],nat[n+label].get(k))
                if k!='subd':
                    case('display_'+n+'_'+k,'native geometry in Blender',params,'independent Blender imports',bpyout[n].get(k),bpyout[n+'-rust'].get(k))
                if n=='panel':case('again_panel_'+k,'roundtrip native shape/attributes',params,'Rust to Blender to Rust',ref[n][k],nat['panel-again'].get(k))
        case('held_mesh','constant leading/trailing physical samples promoted to their actual logical frames',{'frames':[1,2,3,4]},'Blender shape animation to native public sequence reader',ref['held'],nat['held'])
        for attr in ('position','radius','temperature','emission','normals','velocity','uv'):
            case('official_points_'+attr,'official Alembic pointcloud '+attr,
                 {'fixture':'upstream/blender/tests/files/alembic/compare/point_attributes.abc','frames':[0,1,2]},
                 'same official fixture through Blender and native pointcloud_sample',
                 [v[attr] for v in ref['official_points']],[v.get(attr) for v in nat['official_points']])
        hp={'fps':24,'frames':[1,2,3,4],'axis':'Blender XYZ','parents':['Root','Offset','Marker']}
        def expanded(x):
            return {k: v*4 if len(v)==1 else v for k,v in x.items()}
        for k in ('hier_source','hier_native','hier_again'):
            case(k,'nested paths and local translations; held first and last samples',hp,k,expanded(ref['hier_tracks']),expanded(nat[k]))
        case('hier_world','animated inherited world translations',hp,'Rust to Blender',ref['hier_world'],bpyout['hier_world'])
        case('hier_parent','shape/transform parenting',hp,'Rust to Blender',['Offset','Root'],bpyout['hier_parent'])
        for n in ('group_id','persistent_id','occupied'):
            case('source_'+n,'sparse native int32/int64/bool with separate activity bits',dict(coords=COORDS,grids=3),'Blender to Rust',ref[n],nat[n])
            case('write_'+n,'sparse native int32/int64/bool writer ZIP+mask',dict(coords=COORDS,grids=3),'Rust to Blender',ref[n],bpyout.get(n))
        for n in ('density','velocity'):
            params=dict(coords=COORDS,grids=2,directions='Blender/OpenVDB -> native -> Blender/OpenVDB -> native')
            case('source_'+n,'sparse Blosc1, active/inactive leaf and 8/128/4096 tiles',params,'Blender to Rust',ref[n],nat[n])
            case('half_'+n,'half precision stored values',params,'Blender to Rust',ref['half_'+n],nat['half_'+n])
            for mode in ('raw','zip','mask','zipmask'):
                case(mode+'_'+n,'sparse '+mode+' native writer',params,'Rust to Blender with native OpenVDB reader',ref[n],bpyout[mode+'_'+n])
            case('again_'+n,'multi-grid transcode',params,'Rust to Blender to Rust',ref[n],nat['again_'+n])
        for n in KEYS:
            case('source_'+n,'curve geometry and basis',{'spline':n,'samples':1},'Blender to Rust',ref[n],nat[n])
            case('write_'+n,'native curve writer',{'spline':n,'samples':1},'independent Blender imports of native and Blender archives',
                bpyout[n],bpyout[n+'-rust'],'The Blender curves importer does not expose arbitrary knots. No claim about nonempty knot vectors from this test.')
    report={'blender':'5.2.2 LTS','hash':'d13f752e3b9c','cases':cases,'timings_seconds':timings,'summary':{s:sum(c['status']==s for c in cases) for s in sorted({c['status'] for c in cases})}}
    (ROOT/'mapping/codex_alembic_vdb_parity_report.json').write_text(json.dumps(report,indent=2,allow_nan=False)+'\n',encoding='utf-8')
    for c in cases:print(c['case_id'],c['status'],c['max_abs_error'])
    if any(c['status']=='FAILED' for c in cases):raise SystemExit(1)
if __name__=='__main__':
    try:main()
    except Exception as exc:
        # A failed exchange must not leave an older green report in place.
        import traceback
        detail=traceback.format_exc()
        fail=dict(case_id='exchange_execution',blender_version='5.2.2 LTS (required)',build_hash='d13f752e3b9c (required)',
                  feature='full exchange execution',parameters={},random_seed=None,comparison_type='execution',
                  blender_values=None,rust_values=None,max_abs_error=None,max_rel_error=None,tolerance=None,
                  status='FAILED',limitations=str(exc))
        (ROOT/'mapping/codex_alembic_vdb_parity_report.json').write_text(json.dumps({'cases':[fail],'summary':{'FAILED':1},'exception':detail},indent=2)+'\n')
        raise
