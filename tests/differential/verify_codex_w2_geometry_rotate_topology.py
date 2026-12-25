"""True Twist and Topology Slide sculpt gestures, with explicit viewport context."""
import json,tempfile,pathlib,subprocess,sys,os,time
from codex_common import ROOT,HASH,blender
REFERENCE=r"""

import math
for name,alpha,turn,mask in [('quarter',1.,1,[0.]*4),('masked',.5,-1,[0.,.25,.5,1.]),('multi_turn',.5,1,[0.,.25,.5,1.]),('ray_miss_context',1.,1,[0.]*4)]:
 bpy.ops.wm.read_factory_settings(use_empty=True);bpy.ops.mesh.primitive_plane_add(size=.1);o=bpy.context.object;m=o.data;src=[list(v.co)for v in m.vertices]
 m.attributes.new('.sculpt_mask','FLOAT','POINT').data.foreach_set('value',mask)
 bpy.ops.ed.undo_push();bpy.ops.object.mode_set(mode='SCULPT')
 ret=bpy.ops.brush.asset_activate(asset_library_type='ESSENTIALS',relative_asset_identifier='brushes/essentials_brushes-mesh_sculpt.blend/Brush/Twist')
 b=bpy.context.scene.tool_settings.sculpt.brush;b.use_locked_size='SCENE';b.unprojected_size=10.;b.strength=alpha;b.stroke_method='DOTS';b.use_pressure_strength=False;b.use_pressure_size=False;b.use_frontface=False
 b.curve_distance_falloff_preset='CONSTANT';o.data.use_mirror_x=False;o.data.use_mirror_y=False;o.data.use_mirror_z=False
 a=next(a for a in bpy.context.window.screen.areas if a.type=='VIEW_3D');r=next(r for r in a.regions if r.type=='WINDOW');mx,my=r.width/2,r.height/2
 path=[(0,0),(20,0),(0,turn*20)] if name!='multi_turn' else [(0,0),(20,0),(0,20),(-20,1),(-20,-1),(0,-20),(20,0),(0,20)]
 stroke=[dict(name='s'+str(i),mouse=(mx+dx,my+dy),mouse_event=(mx+dx,my+dy),location=[0,0,0],is_start=(i==0),pressure=1.,time=i*.01,size=1000.,x_tilt=0.,y_tilt=0.)for i,(dx,dy)in enumerate(path)]
 with bpy.context.temp_override(area=a,region=r):
  bpy.ops.view3d.view_axis(type='TOP');bpy.ops.view3d.view_selected()
  rr=bpy.ops.sculpt.brush_stroke(stroke=stroke,override_location=(name=='ray_miss_context'))
 bpy.ops.object.mode_set(mode='OBJECT');end=[list(v.co)for v in m.vertices]
 ang=[math.atan2(x[0]*y[1]-x[1]*y[0],x[0]*y[0]+x[1]*y[1])for x,y in zip(src,end)]
 out[name]=dict(type=b.sculpt_brush_type,stroke=list(rr),activate=list(ret),src=src,faces=[list(f.vertices)for f in m.polygons],end=end,angles=ang,expected=[turn*math.pi/2*(alpha**2)*(1-w)*(5 if name=='multi_turn' else 1)for w in mask],mask=mask,alpha=alpha,mouse=path)


import math
for mode in ('DRAG','PINCH','EXPAND'):
 bpy.ops.wm.read_factory_settings(use_empty=True);bpy.ops.mesh.primitive_grid_add(x_subdivisions=3,y_subdivisions=3,size=.2);o=bpy.context.object;m=o.data;src=[list(v.co)for v in m.vertices];faces=[list(f.vertices)for f in m.polygons]
 mask=[(i%4)*.25 for i in range(len(src))];m.attributes.new('.sculpt_mask','FLOAT','POINT').data.foreach_set('value',mask)
 bpy.ops.ed.undo_push();bpy.ops.object.mode_set(mode='SCULPT')
 ret=bpy.ops.brush.asset_activate(asset_library_type='ESSENTIALS',relative_asset_identifier='brushes/essentials_brushes-mesh_sculpt.blend/Brush/Relax Slide')
 b=bpy.context.scene.tool_settings.sculpt.brush;b.use_locked_size='SCENE';b.unprojected_size=10.;b.strength=.5;b.stroke_method='DOTS';b.use_pressure_strength=False;b.use_pressure_size=False;b.use_frontface=False
 b.curve_distance_falloff_preset='CONSTANT';b.slide_deform_type=mode;o.data.use_mirror_x=False;o.data.use_mirror_y=False;o.data.use_mirror_z=False
 a=next(a for a in bpy.context.window.screen.areas if a.type=='VIEW_3D');r=next(r for r in a.regions if r.type=='WINDOW');mx,my=r.width/2,r.height/2
 path=[[0,0,0],[.01,.005,0]]
 stroke=[dict(name='s'+str(i),mouse=(mx+10*i,my+5*i),mouse_event=(mx+10*i,my+5*i),location=loc,is_start=(i==0),pressure=1.,time=i*.01,size=1000.,x_tilt=0.,y_tilt=0.)for i,loc in enumerate(path)]
 with bpy.context.temp_override(area=a,region=r):
  bpy.ops.view3d.view_axis(type='TOP');bpy.ops.view3d.view_selected()
  rr=bpy.ops.sculpt.brush_stroke(stroke=stroke,override_location=False)
 bpy.ops.object.mode_set(mode='OBJECT');end=[list(v.co)for v in m.vertices];out[mode]=dict(type=b.sculpt_brush_type,stroke=list(rr),activate=list(ret),src=src,faces=faces,end=end,mask=mask,alpha=.5,locations=path)
"""
def mesh_lines(r):return [' '.join(map(str,p))for p in r['src']]+[f"{len(f)} "+' '.join(map(str,f))for f in r['faces']]+[' '.join(map(str,r['mask']))]
t=time.monotonic()
with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='w2_stroke_rotate_topology_')as tmp:
 d=pathlib.Path(tmp);b=blender(d,REFERENCE);lines=[]
 for name,r in b.items():
    if name=='ray_miss_context':continue
    mode='ROTATE'if r['type']=='ROTATE'else name
    lines.append(f"{name} {mode} {r['alpha']} {len(r['src'])} {len(r['faces'])}")
    lines+=mesh_lines(r)
    path=r['mouse']if mode=='ROTATE'else r['locations']
    lines.append(str(len(path)));lines+=[' '.join(map(str,p))for p in path]
 p=d/'cases.txt';p.write_text('\n'.join(lines))
 if '--hold-link'in sys.argv:input('Reference ready. Enter to build.')
 subprocess.run(['cargo','build','--profile','test','--offline','--locked','--target-dir','target/codex_w2_geometry','-p','aether_sculpt','--example','codex_w2_rotate_topology'],cwd=ROOT,check=True)
 a=json.loads(subprocess.check_output([ROOT/'target/codex_w2_geometry/debug/examples'/('codex_w2_rotate_topology'+('.exe' if os.name=='nt'else '')),p],cwd=ROOT,text=True,encoding='utf8'))
rows={}
for name,r in b.items():
 if name=='ray_miss_context':
  rows[name]=dict(status='CONTEXT_REQUIRED',blender=r,native=None,comment='override_location=True recomputes ray against current scene; later gestures outside hit can be skipped. Explicit location path uses False. Not a positive rotation comparison.');continue
 x=a[name];y=r['end'];err=max(abs(u-v)for p,q in zip(x,y)for u,v in zip(p,q))if len(x)==len(y)else None
 status='NUMERICAL_MATCH'if err is not None and err<=1e-6 and r['stroke']==['FINISHED'] and r['activate']==['FINISHED'] and r['type'] in ('ROTATE','TOPOLOGY')else 'FAILED'
 rows[name]=dict(status=status,max_abs_error=err,tolerance=1e-6,native=x,blender=r)
(ROOT/'mapping/codex_w2_geometry_rotate_topology.json').write_text(json.dumps(dict(blender='5.2.2 LTS',hash=HASH,duration_seconds=time.monotonic()-t,cases=rows),indent=2,allow_nan=False),encoding='utf8')
print({k:(r['status'],r.get('max_abs_error'))for k,r in rows.items()});sys.exit(int(any(r['status']=='FAILED'for r in rows.values())))
