import json,math,subprocess,tempfile,hashlib
from pathlib import Path
from codex_common import ROOT,HASH,blender
exe=ROOT/'target/mistral_supervisor/build/debug/aether.exe'
rp=ROOT/'mapping/mistral_visual_geometry_world_report.json'
old=json.loads(rp.read_text()) if rp.exists() else None
checks=[];raw={};ref=None
def ck(n,ok,d=None): checks.append({'name':n,'pass':bool(ok),'detail':d})
def close(a,b): return isinstance(a,(int,float)) and isinstance(b,(int,float)) and abs(a-b)<=1e-4
def seq_close(a,b): return isinstance(a,(list,tuple)) and isinstance(b,(list,tuple)) and len(a)==len(b) and all(close(x,y) for x,y in zip(a,b))
def vec(a,b): return seq_close(a,b) and len(a)==3
def get(i,*ks):
 try:
  x=raw[i]
  for k in ks:x=x[k]
  return x
 except Exception:return None
calls=[
 ('create_parent','mesh.create',{'name':'Parent','size':2,'location':[10,0,0]}),
 ('create_child','mesh.create',{'name':'Child','size':2,'location':[2,0,0]}),
 ('scale_parent','operator.execute',{'idname':'object.scale_set','params':{'object':'Parent','scale':[2,3,4]}}),
 ('rotate_parent','operator.execute',{'idname':'object.rotation_set','params':{'object':'Parent','rotation':[0,0,math.pi/2]}}),
 ('parent_child','operator.execute',{'idname':'object.parent_set','params':{'object':'Child','parent':'Parent'}}),
 ('scene_before','scene.inspect',{}),
 ('source_vertices_before','geometry.get_vertices',{'object':'Child','stage':'source'}),
 ('source_bounds_before','geometry.get_bounds',{'object':'Child','stage':'source'}),
 ('source_eval_bounds_before','geometry.get_bounds',{'object':'Child','stage':'evaluated'}),
 ('visual','operator.execute',{'idname':'object.visual_geometry_to_objects','params':{'object':'Child'}}),
 ('scene_after','scene.inspect',{}),
 ('visual_vertices_source','geometry.get_vertices',{'object':'Child_Visual','stage':'source'}),
 ('visual_vertices_evaluated','geometry.get_vertices',{'object':'Child_Visual','stage':'evaluated'}),
 ('visual_bounds_source','geometry.get_bounds',{'object':'Child_Visual','stage':'source'}),
 ('visual_bounds_evaluated','geometry.get_bounds',{'object':'Child_Visual','stage':'evaluated'}),
 ('visual_eval_mesh','geometry.get_evaluated_mesh',{'object':'Child_Visual'}),
 ('source_vertices_after','geometry.get_vertices',{'object':'Child','stage':'source'}),
 ('source_bounds_after','geometry.get_bounds',{'object':'Child','stage':'source'}),
 ('source_eval_bounds_after','geometry.get_bounds',{'object':'Child','stage':'evaluated'}),
 ('invalid_visual','operator.execute',{'idname':'object.visual_geometry_to_objects','params':{'object':'Missing'}}),
 ('scene_after_invalid','scene.inspect',{}),
 ('vertex_parent_cycle','operator.execute',{'idname':'object.vertex_parent_set','params':{'object':'Parent','parent':'Child'}}),
 ('scene_after_cycle','scene.inspect',{})
]
ids={label:i for i,(label,tool,args) in enumerate(calls,1)}
messages=[{'jsonrpc':'2.0','id':0,'method':'initialize','params':{'protocolVersion':'2025-11-25','capabilities':{},'clientInfo':{'name':'probe','version':'1'}}},{'jsonrpc':'2.0','method':'notifications/initialized'}]
messages.extend({'jsonrpc':'2.0','id':i,'method':'tools/call','params':{'name':tool,'arguments':args}} for i,(label,tool,args) in enumerate(calls,1))
try:
 p=subprocess.run([str(exe),'mcp-stdio'],cwd=ROOT,input=chr(10).join(json.dumps(m) for m in messages)+chr(10),text=True,encoding='utf8',capture_output=True,timeout=90)
 ck('process_exit',p.returncode==0,p.returncode)
 for line in p.stdout.splitlines():
  try:o=json.loads(line)
  except json.JSONDecodeError:continue
  if isinstance(o,dict) and isinstance(o.get('id'),int):
   if o['id'] in raw:ck('duplicate_response_id',False,o['id'])
   raw[o['id']]=o
except Exception as ex:ck('protocol_exception',False,repr(ex))
ck('protocol_initialize',get(0,'jsonrpc')=='2.0' and get(0,'id')==0 and get(0,'result','protocolVersion')=='2025-11-25')
ck('protocol_response_count',set(raw)==set(range(len(calls)+1)),len(raw))
def rejected(r):
 if not isinstance(r,dict):return False
 if 'error' in r:return True
 return isinstance(r.get('result'),dict) and r['result'].get('isError') is True
for i,(label,tool,args) in enumerate(calls,1):
 r=raw.get(i)
 if label in ('invalid_visual','vertex_parent_cycle'):ck(label+'_rejected',rejected(r),r)
 else:ck(label+'_success',isinstance(r,dict) and r.get('id')==i and 'error' not in r and isinstance(r.get('result'),dict) and not r['result'].get('isError',False),r)
body=r'''
import bpy,json,math
bpy.ops.object.select_all(action='SELECT');bpy.ops.object.delete(use_global=False)
bpy.ops.mesh.primitive_cube_add(size=2,location=(10,0,0));p=bpy.context.object;p.name='Parent';p.scale=(2,3,4);p.rotation_euler=(0,0,math.pi/2)
bpy.ops.mesh.primitive_cube_add(size=2,location=(2,0,0));c=bpy.context.object;c.name='Child';c.parent=p;c.matrix_parent_inverse.identity();c.location=(2,0,0)
bpy.context.view_layer.update();dg=bpy.context.evaluated_depsgraph_get();e=c.evaluated_get(dg);m=e.to_mesh()
world=[e.matrix_world@x.co for x in m.vertices];source=[x.co.copy() for x in c.data.vertices]
def bounds(v):
 lo=[min(x[i] for x in v) for i in range(3)];hi=[max(x[i] for x in v) for i in range(3)]
 return lo,hi,[(lo[i]+hi[i])/2 for i in range(3)],[hi[i]-lo[i] for i in range(3)]
wlo,whi,wcenter,wdim=bounds(world);slo,shi,scenter,sdim=bounds(source)
out={'world_vertices':[[float(x) for x in v] for v in world],'source_vertices':[[float(x) for x in v] for v in source],'world_min':wlo,'world_max':whi,'world_center':wcenter,'world_dimensions_m':wdim,'min':wlo,'max':whi,'center':wcenter,'dimensions_m':wdim,'source_min':slo,'source_max':shi,'source_dimensions_m':sdim,'vertex_count':len(world),'face_count':len(m.polygons),'source_vertex_count':len(source),'source_face_count':len(c.data.polygons),'source_location':list(c.location),'source_rotation':list(c.rotation_euler),'source_scale':list(c.scale),'source_parent':c.parent.name if c.parent else None}
e.to_mesh_clear();print(json.dumps(out))
'''
with tempfile.TemporaryDirectory(dir=ROOT/'tests') as td:
 try:ref=blender(Path(td),body)
 except Exception as ex:ck('blender_reference_exception',False,repr(ex))
R=ref if isinstance(ref,dict) else {}
ck('blender_reference',isinstance(ref,dict))
def data(label):
 return get(ids[label],'result','structuredContent','data') or {}
def vertices(label):
 return [v['co'] for v in data(label).get('vertices',[])]
def objects(label):
 return data(label).get('objects',[])
def named(label,name):
 return next((o for o in objects(label) if o.get('name')==name),{})
def points_close(a,b):
 return len(a)==len(b)==8 and all(vec(x,y) for x,y in zip(sorted(a),sorted(b)))
for label in ('visual_vertices_source','visual_vertices_evaluated'):
 ck(label+'_world_positions',points_close(vertices(label),R.get('world_vertices',[])),{'actual':vertices(label),'expected':R.get('world_vertices')})
for label in ('visual_bounds_source','visual_bounds_evaluated','source_eval_bounds_before','source_eval_bounds_after'):
 for key,refkey in [('min','world_min'),('max','world_max'),('center','world_center'),('dimensions_m','world_dimensions_m')]:
  ck(label+'_'+key,vec(data(label).get(key),R.get(refkey)),{'actual':data(label).get(key),'expected':R.get(refkey)})
for label in ('source_vertices_before','source_vertices_after'):
 ck(label+'_local',points_close(vertices(label),R.get('source_vertices',[])))
ck('source_local_bounds_unchanged',data('source_bounds_before')==data('source_bounds_after'))
ck('source_object_unchanged',named('scene_before','Child')==named('scene_after','Child') and bool(named('scene_before','Child')))
visual=named('scene_after','Child_Visual');ck('visual_identity_location',vec(visual.get('location'),[0,0,0]),visual)
vm=data('visual_eval_mesh');ck('visual_counts',vm.get('evaluated_vertex_count')==8 and vm.get('evaluated_face_count')==6,vm)
ck('invalid_atomic_objects',objects('scene_after')==objects('scene_after_invalid') and len(objects('scene_after'))==3)
ck('vertex_cycle_atomic_objects',objects('scene_after_invalid')==objects('scene_after_cycle') and len(objects('scene_after_cycle'))==3)
report={'raw_responses':raw,'reference':ref,'exe_sha256':hashlib.sha256(exe.read_bytes()).hexdigest(),'checks':checks,'blender_build_hash':HASH}
if old is not None:report['previous_report']=old
rp.parent.mkdir(parents=True,exist_ok=True);rp.write_text(json.dumps(report,indent=2),encoding='utf8')
raise SystemExit(1 if any(not c['pass'] for c in checks) else 0)
