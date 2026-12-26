"""True transform.vert_slide: clamped, unclamped, even and flipped selected rails."""
import json,tempfile,pathlib,subprocess,sys,os,time
from codex_common import ROOT,HASH,blender
REFERENCE=r"""

import bmesh
for name,val,even,flip,clamp in [('quarter',.25,False,False,True),('negative',-.3,False,False,True),('unclamped_negative',-.3,False,False,False),('clamped_over',1.5,False,False,True),('even',.4,True,False,True),('even_flipped',.4,True,True,True)]:
 bpy.ops.wm.read_factory_settings(use_empty=True)
 coords=[(0.,0.,0.),(2.,0.,0.)]
 m=bpy.data.meshes.new('me');m.from_pydata(coords,[(0,1)],[]);m.update()
 o=bpy.data.objects.new('rail',m);bpy.context.scene.collection.objects.link(o);o.select_set(True);bpy.context.view_layer.objects.active=o
 bpy.context.tool_settings.mesh_select_mode=(True,False,False)
 bpy.ops.object.mode_set(mode='EDIT');bm=bmesh.from_edit_mesh(m)
 for v in bm.verts:v.select_set(v.index==0)
 bm.verts.ensure_lookup_table();bm.select_history.add(bm.verts[0]);bmesh.update_edit_mesh(m)
 area=next(a for a in bpy.context.window.screen.areas if a.type=='VIEW_3D');region=next(r for r in area.regions if r.type=='WINDOW')
 with bpy.context.temp_override(area=area,region=region):
    ret=bpy.ops.transform.vert_slide(value=val,use_even=even,flipped=flip,use_clamp=clamp)
 bpy.ops.object.mode_set(mode='OBJECT');out[name]=dict(ret=list(ret),vertices=[list(v.co)for v in m.vertices],source=coords,rails=[[0,1]],factor=val,even=even,flipped=flip,clamp=clamp)

import bmesh
for name,val,even,flip,clamp in [('multi_even',.4,True,False,True),('multi_flip',.4,True,True,True),('multi_proportion',.4,False,False,True)]:
 bpy.ops.wm.read_factory_settings(use_empty=True)
 coords=[(0.,0.,0.),(2.,0.,0.),(0.,0.,0.),(0.,4.,0.)]
 m=bpy.data.meshes.new('me');m.from_pydata(coords,[(0,1),(2,3)],[]);m.update()
 o=bpy.data.objects.new('rail',m);bpy.context.scene.collection.objects.link(o);o.select_set(True);bpy.context.view_layer.objects.active=o
 bpy.context.tool_settings.mesh_select_mode=(True,False,False)
 bpy.ops.object.mode_set(mode='EDIT');bm=bmesh.from_edit_mesh(m)
 for v in bm.verts:v.select_set(v.index in [0,2])
 bm.verts.ensure_lookup_table();bm.select_history.add(bm.verts[0]);bmesh.update_edit_mesh(m)
 area=next(a for a in bpy.context.window.screen.areas if a.type=='VIEW_3D');region=next(r for r in area.regions if r.type=='WINDOW')
 with bpy.context.temp_override(area=area,region=region):
    ret=bpy.ops.transform.vert_slide(value=val,use_even=even,flipped=flip,use_clamp=clamp)
 bpy.ops.object.mode_set(mode='OBJECT');out[name]=dict(ret=list(ret),vertices=[list(v.co)for v in m.vertices],source=coords,rails=[[0,1],[2,3]],factor=val,even=even,flipped=flip,clamp=clamp)
"""
t=time.monotonic()
with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='w2_transform_vert_slide_')as tmp:
 d=pathlib.Path(tmp);b=blender(d,REFERENCE)
 if '--hold-link'in sys.argv:input('Reference ready. Enter to build.')
 subprocess.run(['cargo','build','--profile','test','--offline','--locked','--target-dir','target/codex_w2_geometry','-p','aether_bmesh','--example','codex_w2_vert_slide'],cwd=ROOT,check=True)
 a=json.loads(subprocess.check_output([ROOT/'target/codex_w2_geometry/debug/examples'/('codex_w2_vert_slide'+('.exe' if os.name=='nt'else ''))],cwd=ROOT,text=True,encoding='utf8'))
rows={}
for k,r in b.items():
 p=a[k];q=r['vertices'];e=max(abs(x-y)for u,v in zip(p,q)for x,y in zip(u,v))if len(p)==len(q)else None
 rows[k]=dict(status='NUMERICAL_MATCH'if 'FINISHED'in r['ret'] and e is not None and e<=1e-6 else 'FAILED',max_abs_error=e,tolerance=1e-6,native=p,blender=r,context='Explicit destination rails, [0,1] clamp, active vertex from only selection or known coincident projected tie first index.')
(ROOT/'mapping/codex_w2_geometry_vert_slide.json').write_text(json.dumps(dict(blender='5.2.2 LTS',hash=HASH,duration_seconds=time.monotonic()-t,cases=rows),indent=2,allow_nan=False),encoding='utf8')
print({k:(r['status'],r['max_abs_error'])for k,r in rows.items()});sys.exit(int(any(r['status']=='FAILED'for r in rows.values())))
