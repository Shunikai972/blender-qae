import json,hashlib,struct,re,subprocess,tempfile,pathlib
from codex_common import ROOT,HASH,blender
EXE=ROOT/"target/mistral_supervisor/build/debug/aether.exe"
REPORT=ROOT/"mapping/mistral_scene_exports_report.json"
N=r"[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?"
def sha(p): return hashlib.sha256(p.read_bytes()).hexdigest() if p.exists() else None
def norm(points): return {n:sorted({tuple(round(float(x),5) for x in p) for p in ps}) for n,ps in points.items()}
def glb(p):
 data=p.read_bytes(); off=12; doc=None; binary=b""
 while off<len(data):
  size,kind=struct.unpack_from("<II",data,off); off+=8; chunk=data[off:off+size]; off+=size
  if kind==0x4E4F534A: doc=json.loads(chunk)
  elif kind==0x004E4942: binary=chunk
 identities={"matrix":[1,0,0,0,0,1,0,0,0,0,1,0,0,0,0,1],"translation":[0,0,0],"rotation":[0,0,0,1],"scale":[1,1,1]}
 for node in doc.get("nodes",[]):
  for key,value in identities.items(): assert key not in node or node[key]==value
 out={}
 for mesh in doc["meshes"]:
  for prim in mesh["primitives"]:
   a=doc["accessors"][prim["attributes"]["POSITION"]]; v=doc["bufferViews"][a["bufferView"]]
   assert a["componentType"]==5126 and a["type"]=="VEC3"
   start=v.get("byteOffset",0)+a.get("byteOffset",0); stride=v.get("byteStride",12)
   out.setdefault(mesh["name"],[]).extend(list(struct.unpack_from("<3f",binary,start+i*stride)) for i in range(a["count"]))
 return out
def usda(p):
 out={}
 for m in re.finditer(r'def Mesh "([^"]+)".*?point3f\[\] points = \[(.*?)\]',p.read_text(),re.S):
  out[m.group(1)]=[[float(x) for x in t] for t in re.findall(r"\(\s*("+N+r")\s*,\s*("+N+r")\s*,\s*("+N+r")\s*\)",m.group(2))]
 return out
def fbx(p):
 out={}; text=p.read_text(errors="replace")
 for m in re.finditer(r'Geometry:\s*\d+,\s*"Geometry::([^"]+)",\s*"Mesh"(.*?)(?=\n\s*Geometry:|\Z)',text,re.S):
  v=re.search(r"Vertices:\s*\*(\d+)\s*\{\s*a:\s*([^}]*)",m.group(2),re.S); assert v
  values=[float(x) for x in v.group(2).split(",") if x.strip()]; assert len(values)==int(v.group(1)) and len(values)%3==0
  out[m.group(1)]=[values[i:i+3] for i in range(0,len(values),3)]
 return out
specs=[("Parent",(10,0,0),None),("Child",(2,0,0),"Parent"),("Grandchild",(0,5,0),"Child")]
body='''import bpy
from mathutils import Matrix
bpy.ops.object.select_all(action="SELECT")
bpy.ops.object.delete(use_global=False)
specs=%r
for name,loc,parent in specs:
 bpy.ops.mesh.primitive_cube_add(size=2,location=loc)
 o=bpy.context.object; o.name=name
 if parent:
  o.parent=bpy.data.objects[parent]; o.matrix_parent_inverse=Matrix.Identity(4); o.location=loc
bpy.context.view_layer.update()
out={"vertices":{o.name:[list(o.matrix_world@v.co) for v in o.data.vertices] for o in bpy.data.objects if o.type=="MESH"}}''' % specs
with tempfile.TemporaryDirectory(dir=ROOT/"tests") as td:
 td=pathlib.Path(td); reference=blender(td,body)["vertices"]; paths={e:td/("scene."+e) for e in ("glb","usda","fbx")}
 messages=[{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"probe","version":"1"}}},{"jsonrpc":"2.0","method":"notifications/initialized"}]
 calls=[("mesh.create",{"name":n,"size":2,"location":list(loc)}) for n,loc,parent in specs]
 for child,parent in (("Child","Parent"),("Grandchild","Child")): calls.append(("operator.execute",{"idname":"object.parent_set","params":{"object":child,"parent":parent}}))
 for ext,path in paths.items():
  tool={"glb":"io.export_scene_glb","usda":"io.export_scene_usda","fbx":"io.export_fbx"}[ext]; calls.append((tool,{"path":str(path)}))
 for i,(tool,args) in enumerate(calls,2): messages.append({"jsonrpc":"2.0","id":i,"method":"tools/call","params":{"name":tool,"arguments":args}})
 error=None
 try:
  proc=subprocess.run([str(EXE),"mcp-stdio"],input="".join(json.dumps(m)+"\n" for m in messages),text=True,capture_output=True,cwd=ROOT,timeout=120)
  responses=[json.loads(line) for line in proc.stdout.splitlines() if line.strip()]; by_id={r.get("id"):r for r in responses}
 except Exception as e:
  proc=None; responses=[]; by_id={}; error=str(e)
 expected={1}|set(range(2,len(calls)+2))
 checks={"process":{"pass":proc is not None and proc.returncode==0},"responses":{"pass":set(by_id)==expected and len(responses)==len(by_id) and all("error" not in r and not r.get("result",{}).get("isError",False) for r in responses)}}
 if error: checks["responses"]["error"]=error
 for ext,parser in {"glb":glb,"usda":usda,"fbx":fbx}.items():
  path=paths[ext]; actual=None; error=None
  try: actual=parser(path)
  except Exception as e: error=str(e)
  passed=actual is not None and set(actual)==set(reference) and norm(actual)==norm(reference)
  checks[ext]={"pass":passed,"actual":actual,"reference":reference,"file_hash":sha(path)}
  if error: checks[ext]["error"]=error
 previous=json.loads(REPORT.read_text()) if REPORT.exists() else None
 report={"hash":str(HASH),"exe":str(EXE),"exe_hash":sha(EXE),"checks":checks,"previous":previous}
 REPORT.parent.mkdir(parents=True,exist_ok=True); REPORT.write_text(json.dumps(report,indent=2))
 raise SystemExit(0 if all(c["pass"] for c in checks.values()) else 1)
