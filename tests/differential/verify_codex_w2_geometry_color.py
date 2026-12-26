"""Blender scene oracle and Rust differential for point sculpt color strokes."""
from pathlib import Path
import tempfile, hashlib, subprocess, sys, json
from codex_common import ROOT, HASH, blender, compare

BODY = r"""
for asset,kind in [('Paint Hard','PAINT'),('Blur','BLUR'),('Smear','SMEAR')]:
 for alpha,steps in [(.5,2),(.8,3),(1.,2)]:
  bpy.ops.wm.read_factory_settings(use_empty=True)
  bpy.context.scene.cycles.use_adaptive_sampling=False
  bpy.ops.mesh.primitive_grid_add(x_subdivisions=3,y_subdivisions=3,size=.2)
  o=bpy.context.object
  m=o.data
  positions=[list(v.co) for v in m.vertices]
  edges=[list(e.vertices) for e in m.edges]
  mask=[(i%5)*.25 for i in range(len(positions))]
  m.attributes.new('.sculpt_mask','FLOAT','POINT').data.foreach_set('value',mask)
  attr=m.color_attributes.new(name='Proof',type='FLOAT_COLOR',domain='POINT')
  m.color_attributes.active_color=attr
  for i,v in enumerate(attr.data):
   v.color=[i%4/4,i//4/4,((i*3)%7)/7,1.]
  read=lambda:[list(v.color)for v in m.color_attributes['Proof'].data]
  before=read()
  bpy.ops.ed.undo_push()
  bpy.ops.object.mode_set(mode='SCULPT')
  ret=bpy.ops.brush.asset_activate(asset_library_type='ESSENTIALS',relative_asset_identifier='brushes/essentials_brushes-mesh_sculpt.blend/Brush/'+asset)
  b=bpy.context.scene.tool_settings.sculpt.brush
  assert b.sculpt_brush_type==kind
  b.use_locked_size='SCENE'
  b.unprojected_size=10.
  b.strength=alpha
  b.stroke_method='DOTS'
  b.use_pressure_strength=False
  b.use_pressure_size=False
  b.use_frontface=False
  b.curve_distance_falloff_preset='CONSTANT'
  bpy.context.scene.tool_settings.sculpt.unified_paint_settings.use_unified_color=False
  b.color=(1.,0.,0.)
  b.flow=1.
  b.density=1.
  b.wet_mix=0.
  b.tip_roundness=1.
  b.blend='MIX'
  b.smear_deform_type='PINCH'
  m.use_mirror_x=m.use_mirror_y=m.use_mirror_z=False
  a=next(a for a in bpy.context.window.screen.areas if a.type=='VIEW_3D')
  r=next(r for r in a.regions if r.type=='WINDOW')
  mx,my=r.width/2,r.height/2
  stroke=[dict(name='p'+str(i),mouse=(mx,my),mouse_event=(mx,my),location=[0,0,0],is_start=(i==0),pressure=1.,time=i*.01,size=1000.,x_tilt=0.,y_tilt=0.)for i in range(steps)]
  with bpy.context.temp_override(area=a,region=r):
   bpy.ops.view3d.view_axis(type='TOP')
   bpy.ops.view3d.view_selected()
   rr=bpy.ops.sculpt.brush_stroke(stroke=stroke,override_location=False)
  bpy.ops.object.mode_set(mode='OBJECT')
  out[kind+'_'+str(alpha)]=dict(kind=kind,mask=mask,positions=positions,edges=edges,before=before,after=read(),alpha=b.strength,steps=steps,color=list(b.color),activate=list(ret),stroke=list(rr))
"""

def oracle():
    with tempfile.TemporaryDirectory(dir=ROOT/'tests',prefix='a1_color_') as td:
        return blender(Path(td),BODY)

if __name__=='__main__':
    data=oracle()

    binary=ROOT/'target/codex_w2_geometry/color_native.exe'
    paths=[ROOT/'crates/aether_sculpt/src/color_w2.rs',ROOT/'tests/differential/codex_w2_color.rs']
    if any(p.stat().st_mtime_ns>binary.stat().st_mtime_ns for p in paths):
        raise SystemExit('Recompile native executable first')
    inputs={k:{field:v[field] for field in ['kind','positions','edges','mask','before','color','alpha','steps']} for k,v in data.items()}
    native=json.loads(subprocess.check_output([binary],input=json.dumps(inputs).encode(),cwd=ROOT))
    assert data.keys()==native.keys() and len(data)==9
    cases={}
    for k,v in data.items():
        err=compare(native[k],v['after'])
        ok=err<=1e-6 and v['stroke']==['FINISHED'] and v['activate']==['FINISHED'] and v['before']!=v['after']
        cases[k]=dict(blender=v,rust=native[k],max_abs_error=err,tolerance=1e-6,status='EXACT_MATCH' if ok and err==0 else 'NUMERICAL_MATCH' if ok else 'FAILED')
        print(k,cases[k]['status'],err)
    report=dict(blender='5.2.2 LTS',hash=HASH,native_sha256=hashlib.sha256(binary.read_bytes()).hexdigest(),
        inputs_sha256={str(p.relative_to(ROOT)):hashlib.sha256(p.read_bytes()).hexdigest() for p in paths},
        scope='Visible planar grid FLOAT_COLOR POINT. Constant full radius, no symmetry, full pressure. Dry MIX, blur and pinch smear at origin.',cases=cases)
    (ROOT/'mapping/codex_w2_geometry_color.json').write_text(json.dumps(report,indent=2,allow_nan=False)+'\n',encoding='utf8')
    sys.exit(int(any(v['status']=='FAILED' for v in cases.values())))
