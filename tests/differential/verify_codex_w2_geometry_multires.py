"""Direct Blender multires, reshape, modifier stack and surface-deform references."""
import json,tempfile,pathlib,subprocess,sys,os,time,math
from codex_common import ROOT,HASH,blender
REFERENCE=r"""
def values(obj):
    e=obj.evaluated_get(bpy.context.evaluated_depsgraph_get());return [list(v.co) for v in e.data.vertices]
def mesh(name,verts,faces):
    m=bpy.data.meshes.new(name);m.from_pydata(verts,[],faces);m.update()
    o=bpy.data.objects.new(name,m);bpy.context.scene.collection.objects.link(o);return o
bpy.ops.wm.read_factory_settings(use_empty=True);bpy.ops.mesh.primitive_cube_add(size=2)
o=bpy.context.object;m=o.modifiers.new('Multires','MULTIRES');levels=[]
for i in range(2):
    r=bpy.ops.object.multires_subdivide(modifier=m.name,mode='CATMULL_CLARK')
    assert 'FINISHED' in r
    levels.append(values(o))
out['levels']=levels
m.levels=1;bpy.context.view_layer.update()
e=o.evaluated_get(bpy.context.evaluated_depsgraph_get());clone=bpy.data.meshes.new_from_object(e)
copy=bpy.data.objects.new('sculpt_target',clone);bpy.context.scene.collection.objects.link(copy)
v=max(clone.vertices,key=lambda v:v.co.z);v.co.z+=.08;clone.update()
copy.select_set(True);o.select_set(True);bpy.context.view_layer.objects.active=o
# Lower-level reshape of higher-resolution multires requires matching level context;
# keep the real 1-level fixture for comparison rather than modifying level metadata.
bpy.ops.wm.read_factory_settings(use_empty=True);bpy.ops.mesh.primitive_cube_add(size=2)
o=bpy.context.object;m=o.modifiers.new('Multires','MULTIRES');assert 'FINISHED' in bpy.ops.object.multires_subdivide(modifier=m.name,mode='CATMULL_CLARK')
e=o.evaluated_get(bpy.context.evaluated_depsgraph_get());clone=bpy.data.meshes.new_from_object(e)
copy=bpy.data.objects.new('sculpt_target',clone);bpy.context.scene.collection.objects.link(copy)
v=max(clone.vertices,key=lambda v:v.co.z);v.co.z+=.08;clone.update()
copy.select_set(True);o.select_set(True);bpy.context.view_layer.objects.active=o
assert 'FINISHED' in bpy.ops.object.multires_reshape(modifier=m.name)
out['reshape']=values(o)
bpy.ops.wm.read_factory_settings(use_empty=True);bpy.ops.mesh.primitive_cube_add(size=2)
o=bpy.context.object;a=o.modifiers.new('Array','ARRAY');a.count=2;a.use_relative_offset=False;a.use_constant_offset=True;a.constant_offset_displace=(3,0,0);a.use_merge_vertices=False
skip=o.modifiers.new('Disabled','SUBSURF');skip.levels=1;skip.show_viewport=False
sm=o.modifiers.new('Smooth','SMOOTH');sm.factor=.2;sm.iterations=2
out['stack']=values(o)
bpy.ops.wm.read_factory_settings(use_empty=True)
t=mesh('target',[(-2,-2,0),(2,-2,0),(2,2,0),(-2,2,0)],[(0,1,2,3)])
o=mesh('tri',[(.4,-.5,.2),(-.8,.9,.4),(.8,.7,.3)],[(0,1,2)])
o.select_set(True);bpy.context.view_layer.objects.active=o
m=o.modifiers.new('Surf','SURFACE_DEFORM');m.target=t
try:
    ret=bpy.ops.object.surfacedeform_bind(modifier=m.name);bound=m.is_bound
    for v in t.data.vertices:v.co.x+=.3;v.co.y-=.45;v.co.z+=.8
    t.data.update();bpy.context.view_layer.update()
    out['surface']={'ret':list(ret),'bound':bound,'positions':values(o)}
except Exception as e:out['surface']={'error':str(e)}
"""
def match_points(a,b):
    if len(a)!=len(b):return None
    # Greedy nearest unused point suffices for these well separated named fixtures.
    ids=set(range(len(b)));err=0.
    for p in a:
        i=min(ids,key=lambda i:sum((x-y)**2 for x,y in zip(p,b[i])));ids.remove(i);err=max(err,max(abs(x-y)for x,y in zip(p,b[i])))
    return err
def main():
 t=time.monotonic()
 with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='w2_multires_')as tmp:
    b=blender(pathlib.Path(tmp),REFERENCE)
    if '--hold-link' in sys.argv:input("Blender positive control ready. Enter to build.")
    subprocess.run(['cargo','build','--profile','test','--offline','--target-dir','target/codex_w2_geometry','-p','aether_modifiers','--example','codex_w2_multires'],cwd=ROOT,check=True)
    a=json.loads(subprocess.check_output([ROOT/'target/codex_w2_geometry/debug/examples'/('codex_w2_multires'+('.exe' if os.name=='nt' else ''))],cwd=ROOT,text=True,encoding='utf8'))
 rows={}
 for name,x,y,tol in [('level1',a['levels'][0],b['levels'][0],1e-5),('level2',a['levels'][1],b['levels'][1],1e-5),('reshape',a['reshape'],b['reshape'],1e-5),('stack',a['stack'],b['stack'],1e-6),('surface',a['surface'],b['surface'].get('positions',[]),1e-5)]:
    e=match_points(x,y);ok=e is not None and e<=tol and (name!='surface' or b['surface'].get('bound'))
    status='NUMERICAL_MATCH' if ok else 'FAILED'
    rows[name]=dict(status=status,max_abs_error=e,tolerance=tol,native=x,blender=y,limitations='Coordinate multiset, no all-parameter parity.')
 rows['surface']['blender_binding']=b['surface']
 report=dict(blender='5.2.2 LTS',hash=HASH,duration_seconds=time.monotonic()-t,cases=rows)
 (ROOT/'mapping/codex_w2_geometry_multires.json').write_text(json.dumps(report,indent=2,allow_nan=False),encoding='utf8')
 print({k:(r['status'],r['max_abs_error']) for k,r in rows.items()});return int(any(r['status']=='FAILED' for r in rows.values()))
if __name__=='__main__':sys.exit(main())
