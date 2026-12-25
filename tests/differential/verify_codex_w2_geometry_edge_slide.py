"""Direct numeric transform.edge_slide in real edit-mode viewport context."""
import json,tempfile,pathlib,subprocess,sys,os,time
from codex_common import ROOT,HASH,blender
REFERENCE=r"""
import bmesh
for name,value,even,flip in [('proportional_positive',.25,False,False),('proportional_negative',-.5,False,False),('even_positive',.25,True,False),('even_flipped',.25,True,True)]:
 bpy.ops.wm.read_factory_settings(use_empty=True)
 p=[(x,y,0)for y in [0.,1.,2.]for x in [0.,1.,3.]]
 f=[(i,i+1,i+4,i+3)for y in range(2)for x in range(2)for i in [3*y+x]]
 m=bpy.data.meshes.new('me');m.from_pydata(p,[],f);m.update()
 o=bpy.data.objects.new('grid',m);bpy.context.scene.collection.objects.link(o);o.select_set(True);bpy.context.view_layer.objects.active=o
 bpy.context.tool_settings.mesh_select_mode=(False,True,False)
 bpy.ops.object.mode_set(mode='EDIT');bm=bmesh.from_edit_mesh(m)
 for v in bm.verts:v.select_set(False)
 for f in bm.faces:f.select_set(False)
 for e in bm.edges:e.select_set(False)
 for e in bm.edges:
    if all(v.co.x==1. for v in e.verts):e.select_set(True);bm.select_history.add(e)
 bmesh.update_edit_mesh(m)
 area=next(a for a in bpy.context.window.screen.areas if a.type=='VIEW_3D');region=next(r for r in area.regions if r.type=='WINDOW')
 with bpy.context.temp_override(area=area,region=region):
    ret=bpy.ops.transform.edge_slide(value=value,use_even=even,flipped=flip,use_clamp=True)
 bpy.ops.object.mode_set(mode='OBJECT')
 out[name]=dict(ret=list(ret),vertices=[list(v.co)for v in m.vertices],value=value,even=even,flipped=flip)
"""
t=time.monotonic()
with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='w2_edge_slide_')as tmp:
 b=blender(pathlib.Path(tmp),REFERENCE)
 if '--hold-link'in sys.argv:input('Reference ready. Enter to build.')
 subprocess.run(['cargo','build','--profile','test','--offline','--target-dir','target/codex_w2_geometry','-p','aether_bmesh','--example','codex_w2_edge_slide'],cwd=ROOT,check=True)
 a=json.loads(subprocess.check_output([ROOT/'target/codex_w2_geometry/debug/examples'/('codex_w2_edge_slide'+('.exe' if os.name=='nt'else ''))],cwd=ROOT,text=True,encoding='utf8'))
rows={}
for k,r in b.items():
 p=a[k];q=r['vertices'];e=max(abs(x-y)for u,v in zip(p,q)for x,y in zip(u,v))if len(p)==len(q)else None
 rows[k]=dict(status='NUMERICAL_MATCH'if 'FINISHED'in r['ret'] and e is not None and e<=1e-6 else 'FAILED',max_abs_error=e,tolerance=1e-6,native=p,blender=r,limitations='Explicit rail context matches this actual modal operator numeric replay; arbitrary projected mouse rail selection unverified.')
(ROOT/'mapping/codex_w2_geometry_edge_slide.json').write_text(json.dumps(dict(blender='5.2.2 LTS',hash=HASH,duration_seconds=time.monotonic()-t,cases=rows),indent=2,allow_nan=False),encoding='utf8')
print({k:(r['status'],r['max_abs_error'])for k,r in rows.items()});sys.exit(int(any(r['status']=='FAILED'for r in rows.values())))
