import os
import json,subprocess,pathlib,hashlib,queue,threading,socket,time
from http.client import HTTPConnection
ROOT=pathlib.Path(__file__).resolve().parents[2]
exe=pathlib.Path(os.environ.get("AETHER_EXE", str(ROOT/"target/debug/aether.exe"))).resolve()
fixture=ROOT/"target/mistral_supervisor/hybrid_hair_surface_fixture.blend"
initial=hashlib.sha256(fixture.read_bytes()).hexdigest()
requests=[{"method":"scene.list","limit":8},{"method":"mesh.page","object_name":"Cube","domain":"face","limit":2}]
def test(http):
    if http:
        with socket.socket() as s:s.bind(("127.0.0.1",0));port=s.getsockname()[1]
        args=[str(exe),"mcp-http",f"127.0.0.1:{port}"]
    else:args=[str(exe),"mcp-stdio"]
    p=subprocess.Popen(args,cwd=ROOT,stdin=subprocess.PIPE,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
    lines=queue.Queue()
    def read():
        while True:
            l=p.stdout.readline()
            if not l:break
            lines.put(l)
    threading.Thread(target=read,daemon=True).start()
    threading.Thread(target=lambda:p.stderr.read(),daemon=True).start()
    counter=0
    def send(method,params,notify=False):
        nonlocal counter
        counter+=1;packet={"jsonrpc":"2.0","method":method,"params":params}
        if not notify:packet["id"]=counter
        wire=json.dumps(packet).encode()
        if http:
            conn=HTTPConnection("127.0.0.1",port,timeout=100)
            try:
                for _ in range(50):
                    try:conn.connect();break
                    except ConnectionRefusedError:time.sleep(.1)
                conn.request("POST","/mcp",wire,{"Content-Type":"application/json","Accept":"application/json, text/event-stream"})
                resp=conn.getresponse();raw=resp.read()
                if notify:assert resp.status==202;return
                assert resp.status==200,(resp.status,raw)
            finally:conn.close()
        else:
            p.stdin.write(wire+b"\n");p.stdin.flush()
            if notify:return
            raw=lines.get(timeout=100)
        data=json.loads(raw);assert data["id"]==counter;return data["result"]
    def call(blend,req):
        return send("tools/call",{"name":"blender.perception.capture","arguments":{"blend_relative":blend,"requests":req}})
    try:
        send("initialize",{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"perception-test","version":"1"}})
        send("notifications/initialized",{},True)
        def tool(n,**args):
            r=send("tools/call",{"name":"blender.perception."+n,"arguments":args})
            return r
        def ok(n,**args):
            r=tool(n,**args);assert not r.get("isError"),r
            return r["structuredContent"]
        spec={"object_name":"Strands","width":160,"height":120,"view":"front","samples":4,"target_mask":True,"focus_world":[0,0,0],"extent_world":1.2,"surface_pixels":[[62,60],[98,60],[80,60]]}
        review=ok("render_review",blend_relative="target/mistral_supervisor/hybrid_hair_surface_fixture.blend",spec=spec)
        a,b,c=review["surface_samples"]["samples"];v0=a["nearest_curve_segment_candidate"];v1=b["nearest_curve_segment_candidate"]
        assert [v0["evaluated_curve_index"],v1["evaluated_curve_index"]]==[0,1] and [v0["source_curve_candidate_index"],v1["source_curve_candidate_index"]]==[0,1]
        assert v0["global_point_indices"]==[0,1] and v1["global_point_indices"]==[3,4] and c["nearest_curve_segment_candidate"] is None
        assert review["target_mask"]["pixels"]==840 and v0["within_radius_plus_tolerance"] and v1["within_radius_plus_tolerance"]
        return {"transport":"http" if http else "stdio","report":review}
    finally:
        if p.poll() is None:p.terminate()
        try:p.wait(timeout=10)
        except subprocess.TimeoutExpired:p.kill();p.wait(timeout=10)
results=[test(False),test(True)]
assert hashlib.sha256(fixture.read_bytes()).hexdigest()==initial
(ROOT/"target/mistral_supervisor/hybrid_mcp_hair_surface_report.json").write_text(json.dumps(results,indent=2))
print("HYBRID_MCP_HAIR_SURFACE_PASS",[r["transport"] for r in results])
