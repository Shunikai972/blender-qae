"""Actual asset Face Set Paint (DRAW_FACE_SETS) brush stroke and face mask thresholds."""
import json,tempfile,pathlib,subprocess,sys,os,time
from codex_common import ROOT,HASH,blender
REFERENCE=r"""
for key,alpha,mask in [('regular',1.,[0.]*4),('fullmask',1.,[1.]*4),('half',.5,[.5]*4),('strongmask',.5,[.9]*4),('mixed',.5,[0.,1.,1.,1.]),('multi_viewport',1.,None)]:
 bpy.ops.wm.read_factory_settings(use_empty=True)
 if key=='multi_viewport':bpy.ops.mesh.primitive_grid_add(x_subdivisions=3,y_subdivisions=2,size=2)
 else:bpy.ops.mesh.primitive_plane_add(size=2)
 o=bpy.context.object;m=o.data;f=m.attributes.new('.sculpt_face_set','INT','FACE')
 src=[3 if i%2 else 1 for i in range(len(f.data))] if key=='multi_viewport' else [3]
 f.data.foreach_set('value',src)
 if mask is not None:m.attributes.new('.sculpt_mask','FLOAT','POINT').data.foreach_set('value',mask)
 bpy.ops.ed.undo_push();bpy.ops.object.mode_set(mode='SCULPT')
 ret=bpy.ops.brush.asset_activate(asset_library_type='ESSENTIALS',relative_asset_identifier='brushes/essentials_brushes-mesh_sculpt.blend/Brush/Face Set Paint')
 b=bpy.context.scene.tool_settings.sculpt.brush;b.use_locked_size='SCENE';b.unprojected_size=10.;b.strength=alpha;b.spacing=200;b.use_pressure_strength=False;b.use_pressure_size=False;b.use_frontface=False
 b.curve_distance_falloff_preset='CONSTANT';o.data.use_mirror_x=False;o.data.use_mirror_y=False;o.data.use_mirror_z=False
 a=next(a for a in bpy.context.window.screen.areas if a.type=='VIEW_3D');r=next(r for r in a.regions if r.type=='WINDOW');mx,my=r.width/2,r.height/2
 stroke=[dict(name='s0',mouse=(mx,my),mouse_event=(mx,my),location=[0,0,0],is_start=True,pressure=1.,time=0.,size=1000.,x_tilt=0.,y_tilt=0.)]
 with bpy.context.temp_override(area=a,region=r):
  bpy.ops.view3d.view_axis(type='TOP');bpy.ops.view3d.view_selected()
  rr=bpy.ops.sculpt.brush_stroke(stroke=stroke,override_location=True)
 bpy.ops.object.mode_set(mode='OBJECT');out[key]=dict(stroke=list(rr),activate=list(ret),brush_type=b.sculpt_brush_type,face_sets=[v.value for v in m.attributes['.sculpt_face_set'].data],mask=mask,alpha=alpha,source=src)
"""
t=time.monotonic()
with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='w2_face_set_')as tmp:
 b=blender(pathlib.Path(tmp),REFERENCE)
 if '--hold-link'in sys.argv:input('Reference ready. Enter to build.')
 subprocess.run(['cargo','build','--profile','test','--offline','--target-dir','target/codex_w2_geometry','-p','aether_sculpt','--example','codex_w2_face_set'],cwd=ROOT,check=True)
 a=json.loads(subprocess.check_output([ROOT/'target/codex_w2_geometry/debug/examples'/('codex_w2_face_set'+('.exe' if os.name=='nt'else ''))],cwd=ROOT,text=True,encoding='utf8'))
rows={}
for k,r in b.items():
 if k=='multi_viewport':
    rows[k]=dict(status='PARTIAL',blender=r,limitations='Multi-face headless viewport coverage differs from nominal brush sphere; no native result inferred from the observed output. Need actual screen-space/raycast cache to compare geometry on this case.')
 else:
    x=a[k];y=r['face_sets'];e=max(abs(u-v)for u,v in zip(x,y))if len(x)==len(y)else None
    rows[k]=dict(status='EXACT_MATCH'if e==0 and 'FINISHED'in r['stroke'] and r['brush_type']=='DRAW_FACE_SETS' else 'FAILED',max_abs_error=e,tolerance=0,native=x,blender=r,limitations='One planar face with controlled constant falloff and whole-face average mask; arbitrary viewport brush cache not covered.')
(ROOT/'mapping/codex_w2_geometry_face_sets.json').write_text(json.dumps(dict(blender='5.2.2 LTS',hash=HASH,duration_seconds=time.monotonic()-t,cases=rows),indent=2,allow_nan=False),encoding='utf8')
print({k:r['status']for k,r in rows.items()});sys.exit(int(any(r['status']=='FAILED'for r in rows.values())))
