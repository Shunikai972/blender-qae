"""Reference-only Nudge/Thumb probe: unresolved scripted viewport projection, not native comparison."""
import json,tempfile,pathlib,time
from codex_common import ROOT,HASH,blender
REFERENCE=r"""

from mathutils import Vector
from bpy_extras.view3d_utils import region_2d_to_location_3d
for asset in ('Nudge','Thumb'):
 bpy.ops.wm.read_factory_settings(use_empty=True);bpy.ops.mesh.primitive_plane_add(size=.1);o=bpy.context.object;m=o.data;src=[list(v.co)for v in m.vertices]
 mask=[0.,.25,.5,1.];m.attributes.new('.sculpt_mask','FLOAT','POINT').data.foreach_set('value',mask)
 bpy.ops.ed.undo_push();bpy.ops.object.mode_set(mode='SCULPT')
 ret=bpy.ops.brush.asset_activate(asset_library_type='ESSENTIALS',relative_asset_identifier='brushes/essentials_brushes-mesh_sculpt.blend/Brush/'+asset)
 b=bpy.context.scene.tool_settings.sculpt.brush;b.use_locked_size='SCENE';b.unprojected_size=10.;b.strength=.5;b.stroke_method='DOTS';b.use_pressure_strength=False;b.use_pressure_size=False;b.use_frontface=False
 b.curve_distance_falloff_preset='CONSTANT';o.data.use_mirror_x=False;o.data.use_mirror_y=False;o.data.use_mirror_z=False
 a=next(a for a in bpy.context.window.screen.areas if a.type=='VIEW_3D');r=next(r for r in a.regions if r.type=='WINDOW');mx,my=r.width/2,r.height/2
 path=[(0,0),(4,2),(7,-2)]
 with bpy.context.temp_override(area=a,region=r):
  bpy.ops.view3d.view_axis(type='TOP');bpy.ops.view3d.view_selected()
  rv=a.spaces.active.region_3d
  coords=[list(region_2d_to_location_3d(r,rv,(mx+dx,my+dy),Vector((0,0,0))))for dx,dy in path]
  stroke=[dict(name='s'+str(i),mouse=(mx+dx,my+dy),mouse_event=(mx+dx,my+dy),location=loc,is_start=(i==0),pressure=1.,time=i*.01,size=1000.,x_tilt=0.,y_tilt=0.)for i,((dx,dy),loc)in enumerate(zip(path,coords))]
  rr=bpy.ops.sculpt.brush_stroke(stroke=stroke,override_location=False)
 bpy.ops.object.mode_set(mode='OBJECT');end=[list(v.co)for v in m.vertices];out[asset]=dict(type=b.sculpt_brush_type,stroke=list(rr),activate=list(ret),src=src,end=end,mask=mask,alpha=.5,locations=coords,mouse=path)
"""
with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='w2_nudge_thumb_context_') as tmp:
 t=time.monotonic();ref=blender(pathlib.Path(tmp),REFERENCE)
rows={}
for name,row in ref.items():
 # Independent bpy_extras viewport projection, not inferred from output.
 delta=[x-y for x,y in zip(row['locations'][-1],row['locations'][0])]
 predicted=[[x+(1-w)*delta[i]*(row['alpha']**2 if i<2 else 0)for i,x in enumerate(p)]for p,w in zip(row['src'],row['mask'])]
 e=max(abs(x-y)for p,q in zip(row['end'],predicted)for x,y in zip(p,q))
 rows[name]=dict(status='CONTEXT_REQUIRED',projection_from_bpy_extras=delta,analytic_tangent_stage_using_projection=predicted,max_abs_error=e,blender=row,limits="Blender viewport projection and cache cannot be inferred by fitting output. No Rust kernel implemented/compared; reference only.")
(ROOT/'mapping/codex_w2_geometry_nudge_thumb_context.json').write_text(json.dumps(dict(blender='5.2.2 LTS',hash=HASH,duration_seconds=time.monotonic()-t,cases=rows),indent=2,allow_nan=False),encoding='utf8')
print({k:(r['status'],r['max_abs_error'])for k,r in rows.items()})
