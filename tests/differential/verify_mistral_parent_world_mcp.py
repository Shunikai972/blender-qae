import hashlib,json,subprocess,tempfile
from pathlib import Path
from codex_common import ROOT,HASH,blender
def req(ok,msg):
    if not ok:raise AssertionError(msg)
def close(a,b):
    return len(a)==len(b) and all(abs(float(x)-float(y))<=1e-6 for x,y in zip(a,b))
def find(x,k):
    if isinstance(x,dict):
        if k in x:return x[k]
        for v in x.values():
            y=find(v,k)
            if y is not None:return y
    elif isinstance(x,list):
        for v in x:
            y=find(v,k)
            if y is not None:return y
    return None
def main():
    report={"checks":{}};path=ROOT/"mapping/mistral_parent_world_mcp_report.json"
    try:
        exe=ROOT/"target/mistral_supervisor/build/debug/aether.exe"
        if not exe.exists():exe=exe.with_name("aether")
        if not exe.exists():raise FileNotFoundError("aether executable not found")
        with exe.open("rb") as f:report["exe_sha256"]=hashlib.file_digest(f,"sha256").hexdigest()
        body=r'''import bpy,json
from mathutils import Matrix
bpy.ops.object.select_all(action='SELECT');bpy.ops.object.delete(use_global=False)
bpy.ops.mesh.primitive_cube_add(size=2,location=(10,0,0));p=bpy.context.object;p.name='Parent'
bpy.ops.mesh.primitive_cube_add(size=2,location=(2,0,0));c=bpy.context.object;c.name='Child';c.parent=p
c.matrix_parent_inverse=Matrix.Identity(4);c.location=(2,0,0);bpy.context.view_layer.update()
vs=[c.matrix_world@v.co for v in c.data.vertices]
center=[sum(v[i] for v in vs)/len(vs) for i in range(3)];lo=[min(v[i] for v in vs) for i in range(3)];hi=[max(v[i] for v in vs) for i in range(3)]
out['result']={'center':center,'min':lo,'max':hi,'count':sum(v.x>10 for v in vs)}'''
        with tempfile.TemporaryDirectory(dir=ROOT/"tests") as td:
            ref=blender(Path(td),body)["result"]
        report["blender"]=ref;report["blender_hash"]=HASH
        reqs=[{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"parent-world-probe","version":"1"}}},{"jsonrpc":"2.0","method":"notifications/initialized"}]
        calls=[(2,"mesh.create",{"name":"Parent","size":2,"location":[10,0,0]}),(3,"mesh.create",{"name":"Child","size":2,"location":[2,0,0]}),(4,"operator.execute",{"idname":"object.parent_set","params":{"object":"Child","parent":"Parent"}}),(5,"scene.inspect",{}),(6,"geometry.get_bounds",{"object":"Child"}),(7,"geometry.query",{"query":"SELECT vertices FROM Child WHERE x > 10"}),(8,"operator.execute",{"idname":"object.parent_set","params":{"object":"Parent","parent":"Child"}}),(9,"scene.inspect",{})]
        reqs += [{"jsonrpc":"2.0","id":i,"method":"tools/call","params":{"name":n,"arguments":a}} for i,n,a in calls]
        p=subprocess.run([str(exe),"mcp-stdio"],input="\n".join(json.dumps(r) for r in reqs)+"\n",text=True,encoding="utf8",capture_output=True,timeout=60,cwd=ROOT)
        report["native"]={"returncode":p.returncode,"stdout":p.stdout,"stderr":p.stderr};responses={}
        for line in p.stdout.splitlines():
            try:o=json.loads(line)
            except json.JSONDecodeError:continue
            if isinstance(o,dict) and isinstance(o.get("id"),(int,float)):responses[int(o["id"])]=o
        report["responses"]=responses;req(p.returncode==0,"native exit code")
        def result(i,error=False):
            r=responses[i];req("error" not in r,repr(r));x=r["result"];req(bool(x.get("isError",False))==error,repr(x));return x
        def check(name,fn):
            try:fn();report["checks"][name]={"pass":True}
            except Exception as e:report["checks"][name]={"pass":False,"error":repr(e)}
        def objects(i):return result(i)["structuredContent"]["data"]["objects"]
        def named(i,n):return next(o for o in objects(i) if (o.get("name") or o.get("object"))==n)
        check("rpc_errors",lambda:[result(i) for i in (1,2,3,4,5,6,7,9)])
        check("inspect",lambda:(req(close(named(5,"Child")["world_location_m"],ref["center"]),"child center"),req(close(named(5,"Parent")["world_location_m"],[10,0,0]),"parent location")))
        check("bounds",lambda:[req(close(result(6)["structuredContent"]["data"][k],ref[k]),k) for k in ("center","min","max")])
        check("query",lambda:req(result(7)["structuredContent"]["result"]["matched_count"]==ref["count"],"matched_count"))
        check("cycle",lambda:result(8,True))
        check("followup",lambda:req(objects(9)==objects(5),"scene changed"))
    except Exception as e:report["error"]=repr(e)
    report["ok"]="error" not in report and bool(report["checks"]) and all(c["pass"] for c in report["checks"].values())
    path.parent.mkdir(parents=True,exist_ok=True);path.write_text(json.dumps(report,indent=2),encoding="utf8")
    if not report["ok"]:raise SystemExit(1)
if __name__=="__main__":main()
