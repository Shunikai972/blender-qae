"""Direct actual SCULPT_OT_mesh_filter exec, LOCAL axes, masked cube."""
import json,tempfile,pathlib,subprocess,sys,os,time
from codex_common import ROOT,HASH,blender
REFERENCE=r"""
for kind in ['SCALE','INFLATE','SPHERE','SMOOTH']:
 for iterations in [1,2]:
    bpy.ops.wm.read_factory_settings(use_empty=True);bpy.ops.mesh.primitive_cube_add(size=2)
    o=bpy.context.object;m=o.data;src=[list(v.co)for v in m.vertices]
    mask=[i/8 for i in range(len(src))];m.attributes.new('.sculpt_mask','FLOAT','POINT').data.foreach_set('value',mask)
    bpy.ops.ed.undo_push();bpy.ops.object.mode_set(mode='SCULPT')
    a=next(a for a in bpy.context.window.screen.areas if a.type=='VIEW_3D');r=next(r for r in a.regions if r.type=='WINDOW')
    with bpy.context.temp_override(area=a,region=r):
      ret=bpy.ops.sculpt.mesh_filter(type=kind,strength=.25,iteration_count=iterations,deform_axis={'X','Z'},orientation='LOCAL')
    bpy.ops.object.mode_set(mode='OBJECT');out[kind+'_'+str(iterations)]=dict(ret=list(ret),src=src,mask=mask,values=[list(v.co)for v in m.vertices],strength=.25,iterations=iterations,axes=['X','Z'])
"""
t=time.monotonic()
with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='w2_mesh_filter_')as tmp:
 b=blender(pathlib.Path(tmp),REFERENCE)
 if '--hold-link'in sys.argv:input('Reference ready. Enter to build.')
 subprocess.run(['cargo','build','--profile','test','--offline','--target-dir','target/codex_w2_geometry','-p','aether_sculpt','--example','codex_w2_mesh_filter'],cwd=ROOT,check=True)
 a=json.loads(subprocess.check_output([ROOT/'target/codex_w2_geometry/debug/examples'/('codex_w2_mesh_filter'+('.exe' if os.name=='nt'else ''))],cwd=ROOT,text=True,encoding='utf8'))
rows={}
for k,r in b.items():
 p=a[k];q=r['values'];e=max(abs(x-y)for u,v in zip(p,q)for x,y in zip(u,v))if len(p)==len(q)else None
 rows[k]=dict(status='NUMERICAL_MATCH'if 'FINISHED'in r['ret'] and e is not None and e<=1e-6 else 'FAILED',max_abs_error=e,tolerance=1e-6,native=p,blender=r)
(ROOT/'mapping/codex_w2_geometry_mesh_filters.json').write_text(json.dumps(dict(blender='5.2.2 LTS',hash=HASH,duration_seconds=time.monotonic()-t,cases=rows),indent=2,allow_nan=False),encoding='utf8')
print({k:(r['status'],r['max_abs_error'])for k,r in rows.items()});sys.exit(int(any(r['status']=='FAILED'for r in rows.values())))
