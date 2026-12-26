"""FBX 7.4 binary native roundtrip against a Blender world-space cube oracle."""
import json,subprocess,tempfile,hashlib,os,math
from pathlib import Path
from codex_common import ROOT,HASH,BLENDER
EXE=ROOT/'target/mistral_supervisor/build/debug/aether.exe'
REPORT=ROOT/'mapping/mistral_binary_fbx_world_report.json'
OLD=json.loads(REPORT.read_text(encoding='utf8')) if REPORT.exists() else None
checks={}; raw={}; reference={}; actual={}; metadata={}
def ck(n,ok,a=None,e=None):checks[n]={'pass':bool(ok),'actual':a,'expected':e}
def mcp(label,calls):
 msgs=[{'jsonrpc':'2.0','id':0,'method':'initialize','params':{'protocolVersion':'2025-11-25','capabilities':{},'clientInfo':{'name':'fbx-world-probe','version':'1'}}},{'jsonrpc':'2.0','method':'notifications/initialized'}]
 msgs.extend({'jsonrpc':'2.0','id':i,'method':'tools/call','params':{'name':tool,'arguments':args}} for i,(tool,args) in enumerate(calls,1))
 p=subprocess.run([str(EXE),'mcp-stdio'],cwd=ROOT,input=''.join(json.dumps(m)+'\n' for m in msgs),text=True,encoding='utf8',capture_output=True,timeout=60)
 rows={}
 for line in p.stdout.splitlines():
  try:o=json.loads(line)
  except json.JSONDecodeError:continue
  if isinstance(o,dict) and isinstance(o.get('id'),int):
   if o['id'] in rows:raise RuntimeError('duplicate RPC id')
   rows[o['id']]=o
 raw[label]={'returncode':p.returncode,'responses':rows,'stderr':p.stderr,'stdout':p.stdout}
 ck(label+'_process',p.returncode==0,p.returncode,0)
 ck(label+'_ids',set(rows)==set(range(len(calls)+1)),sorted(rows),list(range(len(calls)+1)))
 for i,(tool,_) in enumerate(calls,1):
  rr=rows.get(i,{});ck(label+'_'+str(i)+'_'+tool,bool(rr.get('result')) and not rr.get('result',{}).get('isError',False) and 'error' not in rr,rr)
 return rows

def data(row):
 x=row.get('result',{}).get('structuredContent',{});return x.get('data',x)
def near(a,b):
 return len(a)==len(b)==3 and all(math.isfinite(x) and abs(x-y)<=1e-5 for x,y in zip(a,b))
def bijection(a,b):
 if len(a)!=len(b) or len(a)!=8:return False
 remaining=list(b)
 for x in a:
  hits=[i for i,y in enumerate(remaining) if near(x,y)]
  if len(hits)!=1:return False
  remaining.pop(hits[0])
 return not remaining
body = "import bpy; from mathutils import Matrix; bpy.ops.object.select_all(action='SELECT'); bpy.ops.object.delete(use_global=False); bpy.ops.mesh.primitive_cube_add(size=2,location=(10,0,0)); p=bpy.context.object; p.name='Parent'; bpy.ops.mesh.primitive_cube_add(size=2,location=(2,0,0)); c=bpy.context.object; c.name='Child'; c.parent=p; c.matrix_parent_inverse=Matrix.Identity(4); bpy.ops.mesh.primitive_cube_add(size=2,location=(0,5,0)); g=bpy.context.object; g.name='Grandchild'; g.parent=c; g.matrix_parent_inverse=Matrix.Identity(4); bpy.context.view_layer.update(); out['vertices']={o.name:[list(o.matrix_world @ v.co) for v in o.data.vertices] for o in (p,c,g)}"
try:
 with tempfile.TemporaryDirectory(dir=ROOT/'tests') as td:
  td=Path(td); script=td/'oracle.py'; rf=td/'reference.json'; fbx=td/'s.fbx'
  script.write_text("import bpy,json,pathlib\nassert bpy.app.version==(5,2,2) and bpy.app.build_hash.decode()=="+repr(HASH)+"\nout={}\n"+body+"\npathlib.Path("+repr(str(rf))+").write_text(json.dumps(out,allow_nan=False),encoding='utf8')\n",encoding='utf8')
  p=subprocess.run([str(BLENDER),'--background','--factory-startup','--python-exit-code','1','--python',str(script)],env=dict(os.environ,TEMP=str(td),TMP=str(td)),cwd=ROOT,text=True,encoding='utf8',capture_output=True,timeout=60)
  raw['blender']={'returncode':p.returncode,'stdout':p.stdout,'stderr':p.stderr};p.check_returncode();reference=json.loads(rf.read_text(encoding='utf8'))['vertices'];ck('reference_names',set(reference)=={'Parent','Child','Grandchild'},sorted(reference))
  calls=[('mesh.create',{'name':n,'size':2,'location':loc}) for n,loc in [('Parent',[10,0,0]),('Child',[2,0,0]),('Grandchild',[0,5,0])]]
  calls.extend(('operator.execute',{'idname':'object.parent_set','params':{'object':c,'parent':p}}) for c,p in [('Child','Parent'),('Grandchild','Child')]);calls.append(('io.export_fbx_binary',{'path':str(fbx)}));mcp('export',calls)
  blob=fbx.read_bytes();magic=b'Kaydara FBX Binary  '+bytes([0,26,0]);ck('fbx_binary_header',blob.startswith(magic),blob[:23].hex(),magic.hex());metadata={'file_sha256':hashlib.sha256(blob).hexdigest(),'bytes':len(blob),'header_hex':blob[:23].hex()}
  names=['Parent','Child','Grandchild']; rows=mcp('import',[('io.import_fbx',{'path':str(fbx)})]+[('geometry.get_vertices',{'object':n,'stage':'evaluated'}) for n in names]);imported=data(rows.get(1,{})).get('imported_objects',[]);ck('imported_names',sorted(imported)==sorted(names),imported,names)
  for i,name in enumerate(names,2):
   info=data(rows.get(i,{})); actual[name]=[v['co'] for v in info.get('vertices',[])];ck(name+'_world_vertices',bijection(actual[name],reference[name]),actual[name],reference[name])
except Exception as exc: ck('execution_exception',False,repr(exc),'no exception')
report={'scope':'native FBX binary roundtrip world coordinates; not external FBX interoperability','blender_build_hash':HASH,'exe_sha256':hashlib.sha256(EXE.read_bytes()).hexdigest(),'reference':reference,'native':actual,'checks':checks,'metadata':metadata,'raw':raw,'previous':OLD};report['ok']=bool(checks) and all(c['pass'] for c in checks.values())
REPORT.write_text(json.dumps(report,indent=2,allow_nan=False),encoding='utf8')
print('FBX roundtrip',sum(c['pass'] for c in checks.values()),'/',len(checks),'failures',[n for n,c in checks.items() if not c['pass']]);raise SystemExit(0 if report['ok'] else 1)
