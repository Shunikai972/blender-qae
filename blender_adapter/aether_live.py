"""Optional AETHER live Blender bridge. Start explicitly in the 3D View sidebar.
Main-thread bpy only; loopback token required; no file save or arbitrary code.
"""
bl_info={"name":"AETHER Live Perception","author":"AETHER","version":(1,0,0),"blender":(5,2,0),"location":"View3D > Sidebar > AETHER","category":"3D View"}
import bpy
import json,hmac,secrets,threading,queue,uuid
from http.server import HTTPServer,BaseHTTPRequestHandler
from pathlib import Path
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
import aether_perception as api

_MAX=1024*1024
_STATE=None
class Ticket:
    def __init__(self,body):
        self.body=body;self.done=threading.Event();self.cancelled=threading.Event();self.response=None

class Handler(BaseHTTPRequestHandler):
    def log_message(self,*args):pass
    def respond(self,status,payload):
        try:
            data=json.dumps(payload,allow_nan=False,ensure_ascii=True,separators=(",",":")).encode()
            if len(data)>8*1024*1024:status=413;data=b'{"ok":false,"error":"response cap exceeded"}'
            self.send_response(status);self.send_header("Content-Type","application/json")
            self.send_header("Content-Length",str(len(data)));self.end_headers();self.wfile.write(data)
        except (BrokenPipeError,ConnectionResetError,OSError):pass
    def do_POST(self):
        state=self.server.state
        if self.path!="/aether/v1":return self.respond(404,{"ok":False,"error":"unknown path"})
        if not hmac.compare_digest(self.headers.get("Authorization","").encode("utf-8"),("Bearer "+state["token"]).encode("utf-8")):
            return self.respond(401,{"ok":False,"error":"unauthorized"})
        try:
            count=int(self.headers.get("Content-Length","0"))
            if not 0<count<=_MAX:raise ValueError("invalid length")
            self.connection.settimeout(4)
            raw=self.rfile.read(count)
            if len(raw)!=count:raise ValueError("incomplete body")
            body=json.loads(raw)
            if not isinstance(body,dict):raise ValueError("object required")
            t=Ticket(body);state["queue"].put_nowait(t)
        except queue.Full:return self.respond(503,{"ok":False,"error":"busy"})
        except (ValueError,TypeError,OSError):return self.respond(400,{"ok":False,"error":"invalid request"})
        if not t.done.wait(25):
            t.cancelled.set()
            return self.respond(504,{"ok":False,"error":"timeout; outcome may be unknown, re-inspect before retrying"})
        return self.respond(200,t.response)
    def do_GET(self):return self.respond(405,{"ok":False,"error":"POST only"})

class LocalServer(HTTPServer):
    allow_reuse_address=False
    def get_request(self):
        sock,addr=super().get_request();sock.settimeout(4);return sock,addr

def _dispatch(state,body):
    method=body.get("method")
    if method=="ping":return {"session_id":api.SESSION_ID,"allow_repair":state["allow_repair"]}
    if body.get("session_id")!=api.SESSION_ID:raise ValueError("session mismatch")
    if method=="capture":return api.capture(body.get("requests"))
    if method=="repair.particle_settings":
        if not state["allow_repair"]:raise ValueError("repair disabled")
        from aether_perception.particle_repair import repair_settings
        p=body.get("params")
        if not isinstance(p,dict):raise ValueError("invalid particle settings params")
        return repair_settings(api._object(p),api.SESSION_ID,p.get("system_name"),p.get("expected_signature"),p.get("property_name"),p.get("old"),p.get("new"),p.get("max_delta"))
    if method=="repair.edit_shape_key":
        if not state["allow_repair"]:raise ValueError("repair disabled")
        from aether_perception.shape_repair import repair
        p=body.get("params")
        if not isinstance(p,dict):raise ValueError("invalid shape repair params")
        return repair(api._object(p),api.SESSION_ID,p.get("key_name"),p.get("expected_topology_signature"),p.get("expected_shape_signature"),p.get("changes"),p.get("max_displacement_world"))
    if method=="repair.edit_image_pixels":
        if not state["allow_repair"]:raise ValueError("repair disabled")
        from aether_perception.image_repair import edit_image_pixels
        p=body.get("params")
        if not isinstance(p,dict):raise ValueError("invalid image params")
        return edit_image_pixels(api._object(p),api.SESSION_ID,p.get("slot"),p.get("node_name"),p.get("expected_signature"),p.get("changes"),p.get("max_delta"))
    if method=="repair.set_material_socket":
        if not state["allow_repair"]:raise ValueError("repair disabled")
        from aether_perception.material_repair import set_material_socket
        p=body.get("params")
        if not isinstance(p,dict):raise ValueError("invalid material params")
        return set_material_socket(api._object(p),api.SESSION_ID,p.get("slot"),p.get("node_name"),p.get("socket_identifier"),p.get("expected_signature"),p.get("old"),p.get("new"),p.get("max_delta"))
    if method=="repair.move_component":
        if not state["allow_repair"]:raise ValueError("repair disabled")
        from aether_perception.repair_component import move_component
        p=body.get("params")
        if not isinstance(p,dict):raise ValueError("invalid component params")
        return move_component(api._object(p),api.SESSION_ID,p.get("expected_topology_signature"),p.get("expected_position_signature"),p.get("component_id"),p.get("expected_vertex_count"),p.get("world_delta"),p.get("max_displacement_world"))
    if method=="repair.move_source_strands":
        if not state["allow_repair"]:raise ValueError("repair disabled")
        from aether_perception.repair_curves import move_source_strands
        p=body.get("params")
        if not isinstance(p,dict):raise ValueError("invalid strand repair params")
        return move_source_strands(api._object(p),api.SESSION_ID,p.get("expected_topology_signature"),p.get("expected_position_signature"),p.get("changes"),p.get("max_displacement_world"))
    if method=="repair.move_source_vertices":
        if not state["allow_repair"]:raise ValueError("repair disabled")
        from aether_perception.repair import move_source_vertices
        p=body.get("params")
        if not isinstance(p,dict):raise ValueError("invalid repair params")
        return move_source_vertices(api._object(p),api.SESSION_ID,p.get("expected_topology_signature"),p.get("expected_position_signature"),p.get("changes"),p.get("max_displacement_world"))
    raise ValueError("unknown method")

def _tick():
    state=_STATE
    if state is None:return None
    try:t=state["queue"].get_nowait()
    except queue.Empty:return .05
    if not t.cancelled.is_set():
        try:t.response={"ok":True,"result":_dispatch(state,t.body)}
        except Exception as exc:t.response={"ok":False,"error":str(exc)[:2048]}
    else:t.response={"ok":False,"error":"cancelled before execution"}
    t.done.set()
    return .05

def start(allow_repair=False):
    global _STATE
    if _STATE is not None:raise RuntimeError("live bridge already running")
    state={"token":secrets.token_urlsafe(32),"queue":queue.Queue(4),"allow_repair":bool(allow_repair)}
    server=LocalServer(("127.0.0.1",0),Handler);server.state=state;state["server"]=server;state["port"]=server.server_address[1]
    thread=threading.Thread(target=server.serve_forever,kwargs={"poll_interval":.1},daemon=True);state["thread"]=thread
    api.SESSION_ID=str(uuid.uuid4())
    _STATE=state;thread.start()
    bpy.app.timers.register(_tick,first_interval=.05)
    return state["port"]

def stop():
    global _STATE
    state=_STATE;_STATE=None
    if state is None:return
    while True:
        try:t=state["queue"].get_nowait()
        except queue.Empty:break
        t.response={"ok":False,"error":"bridge stopped"};t.done.set()
    state["server"].shutdown();state["server"].server_close()
    if bpy.app.timers.is_registered(_tick):bpy.app.timers.unregister(_tick)

def _load_pre(_):stop()

class AETHER_OT_start(bpy.types.Operator):
    bl_idname="aether.start_perception";bl_label="Start read-only bridge"
    def execute(self,context):
        try:start(False);return {"FINISHED"}
        except Exception as e:self.report({"ERROR"},str(e));return {"CANCELLED"}

class AETHER_OT_start_repair(bpy.types.Operator):
    bl_idname="aether.start_repair";bl_label="Start with bounded vertex repair"
    def invoke(self,context,event):return context.window_manager.invoke_confirm(self,event)
    def execute(self,context):
        try:start(True);return {"FINISHED"}
        except Exception as e:self.report({"ERROR"},str(e));return {"CANCELLED"}

class AETHER_OT_stop(bpy.types.Operator):
    bl_idname="aether.stop_perception";bl_label="Stop bridge"
    def execute(self,context):stop();return {"FINISHED"}

class AETHER_OT_copy_connection(bpy.types.Operator):
    bl_idname="aether.copy_connection";bl_label="Copy connection JSON"
    def execute(self,context):
        if _STATE is None:return {"CANCELLED"}
        context.window_manager.clipboard=json.dumps({"url":f"http://127.0.0.1:{_STATE['port']}/aether/v1","token":_STATE["token"],"session_id":api.SESSION_ID})
        return {"FINISHED"}

class AETHER_PT_perception(bpy.types.Panel):
    bl_label="AETHER Perception";bl_idname="AETHER_PT_perception";bl_space_type="VIEW_3D";bl_region_type="UI";bl_category="AETHER"
    def draw(self,context):
        layout=self.layout
        if _STATE is None:
            layout.operator("aether.start_perception")
            layout.operator("aether.start_repair")
        else:
            layout.label(text=f"Local port: {_STATE['port']}")
            layout.label(text="Controlled repair" if _STATE["allow_repair"] else "Read-only")
            layout.operator("aether.copy_connection")
            layout.operator("aether.stop_perception")

_CLASSES=(AETHER_OT_start,AETHER_OT_start_repair,AETHER_OT_stop,AETHER_OT_copy_connection,AETHER_PT_perception)
def register():
    for cls in _CLASSES:bpy.utils.register_class(cls)
    if _load_pre not in bpy.app.handlers.load_pre:bpy.app.handlers.load_pre.append(_load_pre)
def unregister():
    stop()
    if _load_pre in bpy.app.handlers.load_pre:bpy.app.handlers.load_pre.remove(_load_pre)
    for cls in reversed(_CLASSES):bpy.utils.unregister_class(cls)
if __name__=="__main__":register()
