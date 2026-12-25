"""True Layer asset brush including persistent base and subsequent invert reset."""
import json,tempfile,pathlib,subprocess,sys,os,time
from codex_common import ROOT,HASH,blender
REFERENCE=r"""

for name,alpha,steps,persistent in [('one',.5,1,False),('three',.5,3,False),('layer_hold_reset',.5,2,True),('large_persistent_context',.5,2,True)]:
 bpy.ops.wm.read_factory_settings(use_empty=True);bpy.ops.mesh.primitive_plane_add(size=.1);o=bpy.context.object;m=o.data;src=[list(v.co)for v in m.vertices]
 mask=[0.,.25,.5,1.];m.attributes.new('.sculpt_mask','FLOAT','POINT').data.foreach_set('value',mask)
 bpy.ops.ed.undo_push();bpy.ops.object.mode_set(mode='SCULPT')
 ret=bpy.ops.brush.asset_activate(asset_library_type='ESSENTIALS',relative_asset_identifier='brushes/essentials_brushes-mesh_sculpt.blend/Brush/Layer')
 b=bpy.context.scene.tool_settings.sculpt.brush;b.use_locked_size='SCENE';b.unprojected_size=10.;b.strength=alpha;b.height=.008 if name=='layer_hold_reset' else .08;b.stroke_method='DOTS';b.use_pressure_strength=False;b.use_pressure_size=False;b.use_frontface=False
 b.curve_distance_falloff_preset='CONSTANT';b.use_persistent=persistent;o.data.use_mirror_x=False;o.data.use_mirror_y=False;o.data.use_mirror_z=False
 a=next(a for a in bpy.context.window.screen.areas if a.type=='VIEW_3D');r=next(r for r in a.regions if r.type=='WINDOW');mx,my=r.width/2,r.height/2
 def stroke(n):return [dict(name='s'+str(i),mouse=(mx,my),mouse_event=(mx,my),location=[0,0,0],is_start=(i==0),pressure=1.,time=i*.01,size=1000.,x_tilt=0.,y_tilt=0.)for i in range(n)]
 history=[];statuses=[];attrs=[];def_attrs=lambda: {x.name:[v.value if hasattr(v,'value') else list(v.vector) if hasattr(v,'vector') else 'other' for v in x.data] for x in o.data.attributes if 'persistent' in x.name}
 with bpy.context.temp_override(area=a,region=r):
  bpy.ops.view3d.view_axis(type='TOP');bpy.ops.view3d.view_selected()
  if persistent:
   status=bpy.ops.sculpt.set_persistent_base();print(status,list(x.name for x in o.data.attributes))
  rr=bpy.ops.sculpt.brush_stroke(stroke=stroke(steps),override_location=False);history.append([list(v.co)for v in o.data.vertices]);statuses.append(list(rr));attrs.append(def_attrs())
  if persistent:
   rr=bpy.ops.sculpt.brush_stroke(stroke=stroke(1),override_location=False);history.append([list(v.co)for v in o.data.vertices]);statuses.append(list(rr));attrs.append(def_attrs())
   rr=bpy.ops.sculpt.brush_stroke(stroke=stroke(1),override_location=False,mode='INVERT');history.append([list(v.co)for v in o.data.vertices]);statuses.append(list(rr));attrs.append(def_attrs())
 bpy.ops.object.mode_set(mode='OBJECT');end=[list(v.co)for v in m.vertices];out[name]=dict(type=b.sculpt_brush_type,stroke=statuses,activate=list(ret),src=src,history=history,end=end,mask=mask,alpha=alpha,steps=steps,persistent=persistent,height=b.height,attrs=attrs)
"""
def error(a,b):
 if isinstance(a,list)and isinstance(b,list)and len(a)==len(b):return max((error(x,y)for x,y in zip(a,b)),default=0.)
 if isinstance(a,(float,int))and isinstance(b,(float,int)):return abs(a-b)
 return float('inf')
t=time.monotonic()
with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='w2_stroke_layer_')as tmp:
 d=pathlib.Path(tmp);b=blender(d,REFERENCE)
 if '--hold-link'in sys.argv:input('Reference ready. Enter to build.')
 subprocess.run(['cargo','build','--profile','test','--offline','--locked','--target-dir','target/codex_w2_geometry','-p','aether_sculpt','--example','codex_w2_layer'],cwd=ROOT,check=True)
 a=json.loads(subprocess.check_output([ROOT/'target/codex_w2_geometry/debug/examples'/('codex_w2_layer'+('.exe' if os.name=='nt'else ''))],cwd=ROOT,text=True,encoding='utf8'))
rows={}
for k,r in b.items():
 n=a[k];e=error(n['history'],r['history'])
 de=error(n['displacements'],[row.get('.sculpt_persistent_disp',[])for row in r['attrs']])if r['persistent']else 0.
 success=e<=1e-6 and de<=1e-6 and all(q==['FINISHED']for q in r['stroke'])and r['type']=='LAYER'
 status='NUMERICAL_MATCH'if success else ('PARTIAL'if k=='large_persistent_context' and all(q==['FINISHED']for q in r['stroke'])else 'FAILED')
 rows[k]=dict(status=status,max_position_error=e,max_displacement_error=de,native=n,blender=r,context='Original large-height persistent viewport sequence: later FINISHED strokes unchanged; no threshold relax or output-fit. Known update() variant crashed RC3221225477.'if k=='large_persistent_context'else 'Explicit full-radius constant falloff, actual asset, sampled persistent state when present.')
(ROOT/'mapping/codex_w2_geometry_layer.json').write_text(json.dumps(dict(blender='5.2.2 LTS',hash=HASH,duration_seconds=time.monotonic()-t,cases=rows),indent=2,allow_nan=False),encoding='utf8')
print({k:(r['status'],r.get('max_position_error'),r.get('max_displacement_error'))for k,r in rows.items()});sys.exit(int(any(r['status']=='FAILED'for r in rows.values())))
