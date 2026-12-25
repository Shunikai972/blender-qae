"""Actual multires sculpt asset Erase Multires Displacement with reshape and strokes."""
import json,tempfile,pathlib,subprocess,sys,os,time
from codex_common import ROOT,HASH,blender
REFERENCE=r"""
for kind,strength in [('full',1.),('half',.5)]:
 bpy.ops.wm.read_factory_settings(use_empty=True);bpy.ops.mesh.primitive_cube_add(size=.2)
 o=bpy.context.object;m=o.modifiers.new('Multires','MULTIRES');a=bpy.ops.object.multires_subdivide(modifier=m.name,mode='CATMULL_CLARK');e=o.evaluated_get(bpy.context.evaluated_depsgraph_get());rest=[list(v.co)for v in e.data.vertices]
 clone=bpy.data.meshes.new_from_object(e);copy=bpy.data.objects.new('sculpt_target',clone);bpy.context.scene.collection.objects.link(copy)
 for v in clone.vertices:v.co.z+=.03
 clone.update();copy.select_set(True);o.select_set(True);bpy.context.view_layer.objects.active=o;reshape=bpy.ops.object.multires_reshape(modifier=m.name)
 bpy.data.objects.remove(copy,do_unlink=True);bpy.context.view_layer.objects.active=o;o.select_set(True);bpy.context.view_layer.update()
 before=[list(v.co)for v in o.evaluated_get(bpy.context.evaluated_depsgraph_get()).data.vertices]
 bpy.ops.ed.undo_push();bpy.ops.object.mode_set(mode='SCULPT')
 ret=bpy.ops.brush.asset_activate(asset_library_type='ESSENTIALS',relative_asset_identifier='brushes/essentials_brushes-mesh_sculpt.blend/Brush/Erase Multires Displacement')
 b=bpy.context.scene.tool_settings.sculpt.brush;b.use_locked_size='SCENE';b.unprojected_size=10.;b.strength=strength;b.spacing=200;b.use_pressure_strength=False;b.use_pressure_size=False;b.use_frontface=False
 b.curve_distance_falloff_preset='CONSTANT';o.data.use_mirror_x=False;o.data.use_mirror_y=False;o.data.use_mirror_z=False
 a=next(a for a in bpy.context.window.screen.areas if a.type=='VIEW_3D');r=next(r for r in a.regions if r.type=='WINDOW');mx,my=r.width/2,r.height/2
 stroke=[dict(name='s0',mouse=(mx,my),mouse_event=(mx,my),location=[0,0,.03],is_start=True,pressure=1.,time=0.,size=1000.,x_tilt=0.,y_tilt=0.)]
 with bpy.context.temp_override(area=a,region=r):
  bpy.ops.view3d.view_axis(type='TOP');bpy.ops.view3d.view_selected()
  rr=bpy.ops.sculpt.brush_stroke(stroke=stroke,override_location=True)
 bpy.ops.object.mode_set(mode='OBJECT');bpy.context.view_layer.update();after=[list(v.co)for v in o.evaluated_get(bpy.context.evaluated_depsgraph_get()).data.vertices]
 out[kind]=dict(stroke=list(rr),activate=list(ret),reshape=list(reshape),type=b.sculpt_brush_type,rest=rest,before=before,after=after,alpha=strength)
"""
def err(a,b):
 if len(a)!=len(b):return None
 ids=set(range(len(b)));e=0.
 for p in a:
    i=min(ids,key=lambda i:sum((x-y)**2 for x,y in zip(p,b[i])));ids.remove(i);e=max(e,max(abs(x-y)for x,y in zip(p,b[i])))
 return e
t=time.monotonic()
with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='w2_displacement_eraser_')as tmp:
 b=blender(pathlib.Path(tmp),REFERENCE)
 if '--hold-link'in sys.argv:input('Reference ready. Enter to build.')
 subprocess.run(['cargo','build','--profile','test','--offline','--locked','--target-dir','target/codex_w2_geometry','-p','aether_modifiers','--example','codex_w2_displacement_erase'],cwd=ROOT,check=True)
 a=json.loads(subprocess.check_output([ROOT/'target/codex_w2_geometry/debug/examples'/('codex_w2_displacement_erase'+('.exe' if os.name=='nt'else ''))],cwd=ROOT,text=True,encoding='utf8'))
rows={}
for k,r in b.items():
 errors={n:err(a[k][n],r[n])for n in ('rest','before','after')};valid=all(v is not None and v<=1e-6 for v in errors.values())
 rows[k]=dict(status='NUMERICAL_MATCH'if valid and 'FINISHED'in r['stroke'] and r['type']=='DISPLACEMENT_ERASER'else 'FAILED',max_abs_error=max(errors.values())if all(v is not None for v in errors.values())else None,tolerance=1e-6,errors=errors,native=a[k],blender=r,limitations='Closed cube level1, uniform translated detail, full-radius dab; not arbitrary sculpt grids/tangent-space MDisps equivalence.')
(ROOT/'mapping/codex_w2_geometry_displacement_erase.json').write_text(json.dumps(dict(blender='5.2.2 LTS',hash=HASH,duration_seconds=time.monotonic()-t,cases=rows),indent=2,allow_nan=False),encoding='utf8')
print({k:(r['status'],r['max_abs_error'])for k,r in rows.items()});sys.exit(int(any(r['status']=='FAILED'for r in rows.values())))
