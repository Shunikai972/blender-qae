"""Direct SCENE_PROJECT asset brush stroke vs explicit native ray projection."""
import json,tempfile,pathlib,subprocess,sys,os,time
from codex_common import ROOT,HASH,blender
REFERENCE=r"""
import math
cases=[
 ('down',1.,False,0.,[0.]*4,[(0.,0.,-.5,0.)]),
 ('masked_offset',.5,False,.1,[0.,.25,.5,1.],[(0.,0.,-.5,0.)]),
 ('bidir_nearest',1.,True,0.,[0.]*4,[(0.,0.,-.5,0.),(0.,0.,.2,0.)]),
 ('one_direction_above',1.,False,0.,[0.]*4,[(0.,0.,.2,0.)]),
 ('miss',1.,True,0.,[0.]*4,[(20.,0.,-.5,0.)]),
 ('tilt',.6,False,0.,[0.,.25,.5,.75],[(0.,0.,-.6,.3)])
]
for name,alpha,bidir,minimum,mask,settings in cases:
 bpy.ops.wm.read_factory_settings(use_empty=True)
 targets=[]
 for x,y,z,theta in settings:
    bpy.ops.mesh.primitive_plane_add(size=10,location=(x,y,z),rotation=(0,theta,0))
    target=bpy.context.object;targets.append(dict(p=[list(target.matrix_world @ v.co)for v in target.data.vertices],f=[list(f.vertices)for f in target.data.polygons]))
 bpy.ops.mesh.primitive_plane_add(size=.1);o=bpy.context.object;m=o.data;src=dict(p=[list(v.co)for v in m.vertices],f=[list(f.vertices)for f in m.polygons])
 m.attributes.new('.sculpt_mask','FLOAT','POINT').data.foreach_set('value',mask)
 bpy.ops.ed.undo_push();bpy.ops.object.mode_set(mode='SCULPT')
 ret=bpy.ops.brush.asset_activate(asset_library_type='ESSENTIALS',relative_asset_identifier='brushes/essentials_brushes-mesh_sculpt.blend/Brush/Scene Project')
 b=bpy.context.scene.tool_settings.sculpt.brush;b.use_locked_size='SCENE';b.unprojected_size=10.;b.strength=alpha;b.spacing=200;b.use_pressure_strength=False;b.use_pressure_size=False;b.use_frontface=False
 b.curve_distance_falloff_preset='CONSTANT';b.project_ray_direction_type='PLANE_NORMAL';b.use_bidirectional=bidir;b.minimum_distance=minimum
 o.data.use_mirror_x=False;o.data.use_mirror_y=False;o.data.use_mirror_z=False
 a=next(a for a in bpy.context.window.screen.areas if a.type=='VIEW_3D');r=next(r for r in a.regions if r.type=='WINDOW');mx,my=r.width/2,r.height/2
 stroke=[dict(name='s0',mouse=(mx,my),mouse_event=(mx,my),location=[0,0,0],is_start=True,pressure=1.,time=0.,size=1000.,x_tilt=0.,y_tilt=0.)]
 with bpy.context.temp_override(area=a,region=r):
  bpy.ops.view3d.view_axis(type='TOP');bpy.ops.view3d.view_selected()
  rr=bpy.ops.sculpt.brush_stroke(stroke=stroke,override_location=True)
 bpy.ops.object.mode_set(mode='OBJECT');out[name]=dict(stroke=list(rr),activate=list(ret),brush_type=b.sculpt_brush_type,src=src,targets=targets,values=[list(v.co)for v in m.vertices],mask=mask,alpha=alpha,bidir=bidir,minimum=minimum)
"""
def mesh_lines(m):return [f"{len(m['p'])} {len(m['f'])}"]+[' '.join(map(str,p))for p in m['p']]+[f"{len(f)} "+' '.join(map(str,f))for f in m['f']]
t=time.monotonic()
with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='w2_scene_project_')as tmp:
 d=pathlib.Path(tmp);b=blender(d,REFERENCE);p=d/'cases.txt';lines=[]
 for name,r in b.items():
    lines.append(f"{name} {r['alpha']} {int(r['bidir'])} {r['minimum']} {len(r['targets'])}")
    lines+=mesh_lines(r['src']);lines.append(' '.join(map(str,r['mask'])))
    for m in r['targets']:lines+=mesh_lines(m)
 p.write_text('\n'.join(lines))
 if '--hold-link'in sys.argv:input('Reference ready. Enter to build.')
 subprocess.run(['cargo','build','--profile','test','--offline','--locked','--target-dir','target/codex_w2_geometry','-p','aether_sculpt','--example','codex_w2_scene_project'],cwd=ROOT,check=True)
 a=json.loads(subprocess.check_output([ROOT/'target/codex_w2_geometry/debug/examples'/('codex_w2_scene_project'+('.exe' if os.name=='nt'else '')),p],cwd=ROOT,text=True,encoding='utf8'))
rows={}
for k,r in b.items():
 x=a[k]['vertices'];y=r['values'];e=max(abs(u-v)for p,q in zip(x,y)for u,v in zip(p,q))if len(x)==len(y)else None
 status='NUMERICAL_MATCH'if e is not None and e<=1e-6 and 'FINISHED'in r['stroke'] and r['brush_type']=='SCENE_PROJECT'else 'FAILED'
 rows[k]=dict(status=status,max_abs_error=e,tolerance=1e-6,native=a[k],blender=r,limitations='Planar source normal, known full-radius constant falloff, actual asset stroke, explicit target geometry; no arbitrary screen cache equivalence.')
(ROOT/'mapping/codex_w2_geometry_scene_project.json').write_text(json.dumps(dict(blender='5.2.2 LTS',hash=HASH,duration_seconds=time.monotonic()-t,cases=rows),indent=2,allow_nan=False),encoding='utf8')
print({k:(r['status'],r['max_abs_error'])for k,r in rows.items()});sys.exit(int(any(r['status']=='FAILED'for r in rows.values())))
