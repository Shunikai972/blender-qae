import json,math,subprocess,tempfile,hashlib
from pathlib import Path
from codex_common import ROOT,HASH,blender
exe=ROOT/'target/mistral_supervisor/build/debug/aether.exe'
rp=ROOT/'mapping/mistral_constraint_world_report.json'
old=json.loads(rp.read_text(encoding='utf8')) if rp.exists() else None
checks={};raw={}
def ck(n,ok,actual=None,expected=None): checks[n]={'pass':bool(ok),'actual':actual,'expected':expected}
def near(a,b):
 if isinstance(a,(int,float)) and isinstance(b,(int,float)):return abs(a-b)<=1e-4
 return isinstance(a,list) and isinstance(b,list) and len(a)==len(b) and all(near(x,y) for x,y in zip(a,b))
def points(a,b):
 if len(a)!=len(b) or len(a)!=8:return False
 remaining=list(b)
 for x in a:
  hits=[i for i,y in enumerate(remaining) if near(x,y)]
  if len(hits)!=1:return False
  remaining.pop(hits[0])
 return not remaining
body=r'''
import bpy,json,math
bpy.ops.object.select_all(action='SELECT');bpy.ops.object.delete(use_global=False)
sc=bpy.context.scene
def cube(name,loc):
 bpy.ops.mesh.primitive_cube_add(size=2,location=loc)
 o=bpy.context.object;o.name=name;return o
p=cube('Parent',(10,0,0));p.scale=(2,3,4);p.rotation_euler=(0,0,math.pi/2)
c=cube('Child',(2,0,0));c.parent=p;c.matrix_parent_inverse.identity();c.location=(2,0,0)
t=cube('Target',(4,-2,1))
g=cube('Grandchild',(1,0,0));g.parent=c;g.matrix_parent_inverse.identity();g.location=(1,0,0)
t2=cube('Target2',(-3,5,2))
def copy_location(o,target):
 bpy.ops.object.select_all(action='DESELECT');o.select_set(True);bpy.context.view_layer.objects.active=o
 bpy.ops.object.constraint_add(type='COPY_LOCATION')
 con=o.constraints[-1];con.target=target;con.influence=1.0
 con.use_x=True;con.use_y=True;con.use_z=True
 con.invert_x=False;con.invert_y=False;con.invert_z=False;con.use_offset=False
copy_location(c,t);copy_location(g,t2)
bpy.context.view_layer.update();dg=bpy.context.evaluated_depsgraph_get()
def bounds(v):
 lo=[min(x[i] for x in v) for i in range(3)];hi=[max(x[i] for x in v) for i in range(3)]
 return {'min':lo,'max':hi,'center':[(lo[i]+hi[i])/2 for i in range(3)],'dimensions_m':[hi[i]-lo[i] for i in range(3)]}
def snap(o):
 e=o.evaluated_get(dg);m=e.matrix_world.copy();em=e.to_mesh();em.calc_loop_triangles()
 world=[m@x.co for x in em.vertices];area=0.0
 for tri in em.loop_triangles:
  a,b,d=[world[i] for i in tri.vertices];area+=(b-a).cross(d-a).length/2
 local=[x.co.copy() for x in o.data.vertices];bb=bounds(world)
 out={'matrix_world':[list(r) for r in m],'world_positions':[list(x) for x in world],
  'bounds':bb,'dimensions_m':bb['dimensions_m'],'surface_area_m2':area,
  'vertex_count':len(world),'face_count':len(em.polygons),
  'source_positions':[list(x) for x in local],'source_bounds':bounds(local),
  'source_vertex_count':len(local),'source_face_count':len(o.data.polygons),
  'source_location':list(o.location),'source_matrix_basis':[list(r) for r in o.matrix_basis]}
 e.to_mesh_clear();return out
out={'cases':{'Child':snap(c),'Grandchild':snap(g)},'blender':bpy.app.version_string,'hash':bpy.app.build_hash.decode()}
print(json.dumps(out))
'''

with tempfile.TemporaryDirectory(dir=ROOT/'tests') as td:ref=blender(Path(td),body)
calls=[]
def add(label,tool,args):calls.append((label,tool,args))
def op(label,idname,params):add(label,'operator.execute',{'idname':idname,'params':params})
for n,loc in [('Parent',[10,0,0]),('Child',[2,0,0]),('Target',[4,-2,1]),('Grandchild',[1,0,0]),('Target2',[-3,5,2])]:add(n,'mesh.create',{'name':n,'size':2,'location':loc})
op('scale','object.scale_set',{'object':'Parent','scale':[2,3,4]});op('rotation','object.rotation_set',{'object':'Parent','rotation':[0,0,math.pi/2]})
op('parent_child','object.parent_set',{'object':'Child','parent':'Parent'});op('parent_grandchild','object.parent_set',{'object':'Grandchild','parent':'Child'})
for name,target in [('Child','Target'),('Grandchild','Target2')]:
 op(name+'_add','object.constraint_add',{'object':name,'type':'COPY_LOCATION'})
 add(name+'_configure','constraint.configure',{'object':name,'constraint':'Copy Location','target_object':target,'influence':1.0})
 add(name+'_inspect','constraint.inspect',{'object':name})
 add(name+'_bounds','geometry.get_bounds',{'object':name,'stage':'evaluated'})
 add(name+'_source','geometry.get_bounds',{'object':name,'stage':'source'})
 add(name+'_mesh','geometry.get_evaluated_mesh',{'object':name})
 add(name+'_vertices','geometry.get_vertices',{'object':name,'stage':'evaluated'})
add('scene','scene.inspect',{})
add('invalid','constraint.configure',{'object':'Child','constraint':'Copy Location','target_object':'DoesNotExist'})
op('cycle','object.parent_set',{'object':'Parent','parent':'Grandchild'});add('followup','scene.inspect',{})
ids={label:i for i,(label,_,_) in enumerate(calls,1)}
msgs=[{'jsonrpc':'2.0','id':0,'method':'initialize','params':{'protocolVersion':'2025-11-25','capabilities':{},'clientInfo':{'name':'probe','version':'1'}}},{'jsonrpc':'2.0','method':'notifications/initialized'}]
msgs.extend({'jsonrpc':'2.0','id':i,'method':'tools/call','params':{'name':tool,'arguments':args}} for i,(_,tool,args) in enumerate(calls,1))
p=subprocess.run([str(exe),'mcp-stdio'],cwd=ROOT,input=''.join(json.dumps(m)+'\n' for m in msgs),text=True,encoding='utf8',capture_output=True,timeout=60)
for line in p.stdout.splitlines():
 try:o=json.loads(line)
 except json.JSONDecodeError:continue
 if isinstance(o,dict) and isinstance(o.get('id'),int):assert o['id'] not in raw;raw[o['id']]=o
ck('rpc',p.returncode==0 and set(raw)==set(range(len(calls)+1)),list(raw))
def result(label):return raw.get(ids[label],{}).get('result',{})
def data(label):
 x=result(label).get('structuredContent',{});return x.get('data',x)
for label,_,_ in calls:ck(label+'_rpc',bool(result(label)) and bool(result(label).get('isError',False))==(label in ('invalid','cycle')),result(label))
for name in ('Child','Grandchild'):
 e=ref['cases'][name];c=data(name+'_inspect');b=data(name+'_bounds');v=data(name+'_vertices');m=data(name+'_mesh');s=data(name+'_source');o=next((x for x in data('scene').get('objects',[]) if x.get('name')==name),{})
 ck(name+'_constraint_matrix',near(c.get('evaluated_matrix'),e['matrix_world']),c.get('evaluated_matrix'),e['matrix_world'])
 ck(name+'_scene_location',near(o.get('world_location_m'),[e['matrix_world'][i][3] for i in range(3)]),o)
 ck(name+'_constraint_context',o.get('world_matrix_context')=='canonical_constraint_graph',o)
 for k in ('center','min','max','dimensions_m'):ck(name+'_bounds_'+k,near(b.get(k),e['bounds'][k]),b.get(k),e['bounds'][k])
 ck(name+'_source_size',near(s.get('dimensions_m'),e['source_bounds']['dimensions_m']),s)
 ck(name+'_area',near(m.get('surface_area_m2'),e['surface_area_m2']),m.get('surface_area_m2'),e['surface_area_m2'])
 vv=[x['co'] for x in v.get('vertices',[])];ck(name+'_vertices',points(vv,e['world_positions']),vv,e['world_positions'])
ck('atomic_rejections',data('scene').get('objects')==data('followup').get('objects') and len(data('scene').get('objects',[]))==5)
rp.write_text(json.dumps({'exe_sha256':hashlib.sha256(exe.read_bytes()).hexdigest(),'blender_build_hash':HASH,'reference':ref,'raw_responses':raw,'checks':checks,'previous':old},indent=2),encoding='utf8')
raise SystemExit(0 if all(x['pass'] for x in checks.values()) else 1)
