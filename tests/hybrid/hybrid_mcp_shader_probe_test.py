import os
import json,subprocess,pathlib,hashlib,queue,threading,socket,time
from http.client import HTTPConnection
ROOT=pathlib.Path(__file__).resolve().parents[2]
exe=pathlib.Path(os.environ.get("AETHER_EXE", str(ROOT/"target/debug/aether.exe"))).resolve()
fixture=ROOT/"target/mistral_supervisor/hybrid_shader_probe_fixture.blend"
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
        rel="target/mistral_supervisor/hybrid_shader_probe_fixture.blend"
        probes=[{"slot":i,"node_name":"Principled BSDF","input_identifier":n} for i,n in [(0,"Roughness"),(0,"Metallic"),(0,"Base Color"),(1,"Roughness")]]
        spec={"object_name":"TwoPanels","width":160,"height":120,"view":"front","samples":4,"target_mask":True,"surface_pixels":[[55,55],[65,70],[105,60],[0,0]],"shader_probes":probes}
        review=ok("render_review",blend_relative=rel,spec=spec);rows=review["surface_samples"]["samples"]
        assert [x["rendered_material_probe_id"] for x in rows]==[1,1,2,None]
        v0,v1,v2,v3=[x["shader_probe_values"] for x in rows]
        assert abs(v0[0]-v1[0])>.01 and abs(v0[1]-.3)<1e-5 and v0[3] is None and v2[:3]==[None,None,None] and abs(v2[3]-.75)<1e-5 and v3==[None]*4
        assert all(abs(a-b)<1e-5 for a,b in zip(v0[2],[.2,.4,.6]))
        assert not list((ROOT/review["image_relative"]).parent.glob("*.exr"))
        assert tool("render_review",blend_relative=rel,spec={**spec,"shader_probes":[{**probes[0],"input_identifier":"Normal"}]}).get("isError")
        assert tool("render_review",blend_relative=rel,spec={**spec,"shader_probes":[probes[0],probes[0]]}).get("isError")
        assert tool("render_review",blend_relative=rel,spec={**spec,"surface_pixels":None}).get("isError")
        assert tool("render_review",blend_relative=rel,spec={**spec,"shader_probes":[{**probes[0],"slot":99}]}).get("isError")
        ss=ok("session_open",blend_relative=rel,allow_repair=True);sid=ss["session_id"]
        q={"method":"material.socket_state","object_name":"TwoPanels","slot":1,"node_name":"Principled BSDF","socket_identifier":"Roughness"}
        before=ok("session_capture",session_id=sid,requests=[q])["results"][0]["data"]
        assert abs(before["value"]-.75)<1e-5
        edit=ok("session_repair",session_id=sid,params={"kind":"material_socket","object_name":"TwoPanels","slot":1,"node_name":"Principled BSDF","socket_identifier":"Roughness","expected_signature":before["socket_state_signature"],"old":before["value"],"new":.4,"max_delta":.36})
        assert edit["other_tracked_socket_state_unchanged"] and abs(edit["new"]-.4)<1e-5
        ex=ok("session_export_copy",session_id=sid,confirm_copy=True);assert ex["source_sha256"]==initial and ex["copy_sha256"]==hashlib.sha256((ROOT/ex["blend_relative"]).read_bytes()).hexdigest()
        assert ok("session_close",session_id=sid)["saved"] is False
        after_review=ok("render_review",blend_relative=ex["blend_relative"],spec=spec);after_rows=after_review["surface_samples"]["samples"]
        assert abs(after_rows[2]["shader_probe_values"][3]-.4)<1e-5
        assert [x["shader_probe_values"] for x in after_rows[:2]]==[x["shader_probe_values"] for x in rows[:2]]
        reopened=ok("capture",blend_relative=ex["blend_relative"],requests=[q])["results"][0]["data"];assert abs(reopened["value"]-.4)<1e-5
        return {"transport":"http" if http else "stdio","report":review,"edit":edit,"copy":ex,"after_review":after_review,"rejected":4}
    finally:
        if p.poll() is None:p.terminate()
        try:p.wait(timeout=10)
        except subprocess.TimeoutExpired:p.kill();p.wait(timeout=10)
results=[test(False),test(True)]
assert hashlib.sha256(fixture.read_bytes()).hexdigest()==initial
(ROOT/"target/mistral_supervisor/hybrid_mcp_shader_probe_report.json").write_text(json.dumps(results,indent=2))
print("HYBRID_MCP_SHADER_PROBE_PASS",[r["transport"] for r in results])
