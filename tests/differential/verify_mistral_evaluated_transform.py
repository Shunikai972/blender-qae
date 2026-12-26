import json,math,subprocess,tempfile,hashlib
from pathlib import Path
from codex_common import ROOT,HASH,blender
exe=ROOT/'target/mistral_supervisor/build/debug/aether.exe'
rp=ROOT/'mapping/mistral_evaluated_transform_report.json'
old=json.loads(rp.read_text()) if rp.exists() else None
checks=[];raw={};ref=None
def ck(n,ok,d=None): checks.append({'name':n,'pass':bool(ok),'detail':d})
def close(a,b): return isinstance(a,(int,float)) and isinstance(b,(int,float)) and abs(a-b)<=1e-4
def vec(a,b): return isinstance(a,list) and isinstance(b,list) and len(a)==len(b)==3 and all(close(x,y) for x,y in zip(a,b))
def get(i,*ks):
 try:
  x=raw[i]
  for k in ks:x=x[k]
  return x
 except Exception:return None
body=r'''
import bpy,json,math
bpy.ops.object.select_all(action='SELECT');bpy.ops.object.delete(use_global=False)
bpy.ops.mesh.primitive_cube_add(size=2,location=(10,0,0));p=bpy.context.object;p.name='Parent';p.scale=(2,3,4);p.rotation_euler=(0,0,math.pi/2)
bpy.ops.mesh.primitive_cube_add(size=2,location=(2,0,0));c=bpy.context.object;c.name='Child';c.parent=p;c.matrix_parent_inverse.identity();c.location=(2,0,0)
bpy.context.view_layer.update();dg=bpy.context.evaluated_depsgraph_get();e=c.evaluated_get(dg);m=e.to_mesh();v=[e.matrix_world@x.co for x in m.vertices]
lo=[min(x[i] for x in v) for i in range(3)];hi=[max(x[i] for x in v) for i in range(3)]
m.calc_loop_triangles();area=0.0
for t in m.loop_triangles:
 a,b,d=[v[i] for i in t.vertices];area+=(b-a).cross(d-a).length/2
sv=[x.co for x in c.data.vertices];slo=[min(x[i] for x in sv) for i in range(3)];shi=[max(x[i] for x in sv) for i in range(3)]
out={'center':[(lo[i]+hi[i])/2 for i in range(3)],'min':lo,'max':hi,'dimensions_m':[hi[i]-lo[i] for i in range(3)],'surface_area_m2':area,'vertex_count':len(v),'face_count':len(m.polygons),'source_dimensions_m':[shi[i]-slo[i] for i in range(3)]}
e.to_mesh_clear();print(json.dumps(out))
'''
messages=[{'jsonrpc':'2.0','id':0,'method':'initialize','params':{'protocolVersion':'2025-11-25','capabilities':{},'clientInfo':{'name':'probe','version':'1'}}},{'jsonrpc':'2.0','method':'notifications/initialized'}]
calls=[('mesh.create',{'name':'Parent','size':2,'location':[10,0,0]}),('mesh.create',{'name':'Child','size':2,'location':[2,0,0]}),('operator.execute',{'idname':'object.scale_set','params':{'object':'Parent','scale':[2,3,4]}}),('operator.execute',{'idname':'object.rotation_set','params':{'object':'Parent','rotation':[0,0,math.pi/2]}}),('operator.execute',{'idname':'object.parent_set','params':{'object':'Child','parent':'Parent'}}),('geometry.get_evaluated_mesh',{'object':'Child'}),('geometry.get_bounds',{'object':'Child','stage':'evaluated'}),('geometry.get_bounds',{'object':'Child','stage':'source'})]
messages.extend({'jsonrpc':'2.0','id':i,'method':'tools/call','params':{'name':tool,'arguments':args}} for i,(tool,args) in enumerate(calls,1))
try:
 p=subprocess.run([str(exe),'mcp-stdio'],cwd=ROOT,input=''.join(json.dumps(m)+'\n' for m in messages),text=True,encoding='utf8',capture_output=True,timeout=60)
 ck('process_exit',p.returncode==0,p.returncode)
 for line in p.stdout.splitlines():
  try:o=json.loads(line)
  except json.JSONDecodeError:continue
  if isinstance(o,dict) and isinstance(o.get('id'),int):
   assert o['id'] not in raw
   raw[o['id']]=o
except Exception as ex:ck('protocol_exception',False,repr(ex))
ck('protocol_initialize',get(0,'jsonrpc')=='2.0' and get(0,'id')==0 and get(0,'result','protocolVersion')=='2025-11-25')
ck('protocol_response_count',set(raw)==set(range(9)),len(raw))
for i in range(1,9):
 r=raw.get(i);ck(f'tool_{i}_success',isinstance(r,dict) and r.get('id')==i and 'error' not in r and isinstance(r.get('result'),dict) and not r['result'].get('isError',False),r)
with tempfile.TemporaryDirectory(dir=ROOT/'tests') as td:
 try:ref=blender(Path(td),body)
 except Exception as ex:ck('blender_reference_exception',False,repr(ex))
R=ref if isinstance(ref,dict) else {};ck('blender_reference',isinstance(ref,dict))
em=get(6,'result','structuredContent','data');bd=get(7,'result','structuredContent','data');em=em if isinstance(em,dict) else {};bd=bd if isinstance(bd,dict) else {}
def cnt(d,s,k):
 x=d.get(s,{})
 return x.get(k) if isinstance(x,dict) and k in x else d.get(s+'_'+k,d.get(('eval' if s=='evaluated' else s)+'_'+k))
eb=bd;sd=get(8,'result','structuredContent','data');sdims=sd.get('dimensions_m') if isinstance(sd,dict) else None
for n,a,b in [('dimensions',em.get('dimensions_m'),R.get('dimensions_m')),('bounds_center',eb.get('center'),R.get('center')),('bounds_min',eb.get('min'),R.get('min')),('bounds_max',eb.get('max'),R.get('max'))]:ck(n+'_matches_blender',vec(a,b),{'actual':a,'expected':b})
ck('reference_dimensions_sanity',vec(R.get('dimensions_m'),[6,4,8]),R.get('dimensions_m'))
ck('area_matches_blender',close(em.get('surface_area_m2'),R.get('surface_area_m2')),{'actual':em.get('surface_area_m2'),'expected':R.get('surface_area_m2')})
ck('reference_area_sanity',close(R.get('surface_area_m2'),208),R.get('surface_area_m2'))
ck('vertex_counts',cnt(em,'source','vertex_count')==8 and cnt(em,'evaluated','vertex_count')==8 and R.get('vertex_count')==8,em)
ck('face_counts',cnt(em,'source','face_count')==6 and cnt(em,'evaluated','face_count')==6 and R.get('face_count')==6,em)
ck('source_local_dimensions',vec(sdims,[2,2,2]) and vec(sdims,R.get('source_dimensions_m')),sdims)
report={'raw_responses':raw,'reference':ref,'exe_sha256':hashlib.sha256(exe.read_bytes()).hexdigest(),'checks':checks}
if isinstance(HASH,str):report['blender_build_hash']=HASH
if old is not None:report['previous_report']=old
rp.parent.mkdir(parents=True,exist_ok=True);rp.write_text(json.dumps(report,indent=2))
raise SystemExit(1 if any(not c['pass'] for c in checks) else 0)
