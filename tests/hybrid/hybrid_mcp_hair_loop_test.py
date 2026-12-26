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
        chosen=v1["source_curve_candidate_index"]
        ss=ok("session_open",blend_relative="target/mistral_supervisor/hybrid_hair_surface_fixture.blend",allow_repair=True);sid=ss["session_id"]
        q={"method":"curves.page","object_name":"Strands","stage":"source","limit":2,"point_limit":3,"include_signature":True}
        before=ok("session_capture",session_id=sid,requests=[q])["results"][0]["data"]
        old=before["strands"][chosen]["root_local"];new=[old[0]-.2,old[1],old[2]]
        edit=ok("session_repair",session_id=sid,params={"kind":"strand","object_name":"Strands","expected_topology_signature":before["topology_signature"],"expected_position_signature":before["position_signature"],"changes":[{"curve_index":chosen,"old_root":old,"new_root":new}],"max_displacement_world":.21})
        assert edit["curves_changed"]==[1] and edit["points_changed"]==[3,4,5] and edit["other_points_unchanged"]
        after=ok("session_capture",session_id=sid,requests=[q])["results"][0]["data"]
        assert before["strands"][0]["root_local"]==after["strands"][0]["root_local"] and abs(before["strands"][1]["length_world"]-after["strands"][1]["length_world"])<1e-6
        ex=ok("session_export_copy",session_id=sid,confirm_copy=True);assert ex["source_sha256"]==initial and ex["copy_sha256"]==hashlib.sha256((ROOT/ex["blend_relative"]).read_bytes()).hexdigest()
        assert ok("session_close",session_id=sid)["saved"] is False
        after_review=ok("render_review",blend_relative=ex["blend_relative"],spec={**spec,"surface_pixels":[[62,60],[98,60],[86,60]]})
        aa,bb,cc=after_review["surface_samples"]["samples"];assert [x["selected_object_at_pixel"] for x in (aa,bb,cc)]==[True,False,True]
        assert aa["nearest_curve_segment_candidate"]["source_curve_candidate_index"]==0 and cc["nearest_curve_segment_candidate"]["source_curve_candidate_index"]==1
        reopened=ok("capture",blend_relative=ex["blend_relative"],requests=[q])["results"][0]["data"];assert reopened["position_signature"]==after["position_signature"]
        return {"transport":"http" if http else "stdio","report":review,"edit":edit,"copy":ex,"after_review":after_review}
    finally:
        if p.poll() is None:p.terminate()
        try:p.wait(timeout=10)
        except subprocess.TimeoutExpired:p.kill();p.wait(timeout=10)
results=[test(False),test(True)]
assert hashlib.sha256(fixture.read_bytes()).hexdigest()==initial
(ROOT/"target/mistral_supervisor/hybrid_mcp_hair_loop_report.json").write_text(json.dumps(results,indent=2))
print("HYBRID_MCP_HAIR_LOOP_PASS",[r["transport"] for r in results])
