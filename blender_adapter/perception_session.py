"""Persistent private NDJSON worker in official Blender, main-thread only.

Use --allow-repair only on a disposable scene/copy. No source saves, explicit copy-only export, no scripts supplied
by clients, no sockets exposed. All commands are typed and requests bounded.
"""
import argparse,json,sys
from pathlib import Path
sys.path.insert(0,str(Path(__file__).resolve().parent))
import aether_perception as api
PREFIX="AETHER_JSON "
MAX_LINE=1024*1024

def emit(id,ok,**fields):
    payload=json.dumps({"request_id":id,"ok":ok,**fields},allow_nan=False,ensure_ascii=True,separators=(",",":"))
    if len(payload)>8*1024*1024:payload=json.dumps({"request_id":id,"ok":False,"error":"response cap exceeded"})
    sys.stdout.write(PREFIX+payload+"\n");sys.stdout.flush()

def invalid_constant(value):raise ValueError("nonfinite JSON value")
def main():
    parser=argparse.ArgumentParser();parser.add_argument("--allow-repair",action="store_true")
    args=parser.parse_args(sys.argv[sys.argv.index("--")+1:] if "--" in sys.argv else [])
    tainted=False
    while True:
        raw=sys.stdin.buffer.readline(MAX_LINE+2)
        if not raw:return
        if len(raw.rstrip(b"\r\n"))>MAX_LINE or not raw.endswith(b"\n"):emit(None,False,error="invalid line length");return
        rid=None
        try:
            r=json.loads(raw,parse_constant=invalid_constant)
            if not isinstance(r,dict) or type(r.get("id")) not in (str,int):raise ValueError("invalid request")
            rid=r["id"]
            if isinstance(rid,str) and len(rid)>128:raise ValueError("request id too long")
            method=r.get("method")
            if method=="ping":
                emit(rid,True,session_id=api.SESSION_ID,allow_repair=args.allow_repair);continue
            if r.get("session_id")!=api.SESSION_ID:raise ValueError("session mismatch")
            if tainted and method not in ("capture","close"):raise ValueError("session quarantined; discard and reopen")
            if method=="capture":
                emit(rid,True,result=api.capture(r.get("requests")))
            elif method=="sample.frames":
                from aether_perception.animation import sample_frames
                emit(rid,True,result=sample_frames(r.get("frames"),r.get("requests")))
            elif method=="diagnostic.deformation":
                from aether_perception.deformation import deformation_report
                p=r.get("params")
                if not isinstance(p,dict):raise ValueError("invalid deformation params")
                emit(rid,True,result=deformation_report(api._object(p),p.get("reference_frame"),p.get("target_frame"),p.get("max_ratio",1.5),p.get("min_ratio",.67),p.get("limit",64)))
            elif method=="diagnostic.modifier_trace":
                from aether_perception.modifier_trace import modifier_trace
                import uuid
                p=r.get("params")
                if not isinstance(p,dict):raise ValueError("invalid trace params")
                emit(rid,True,result=modifier_trace(api._object(p),str(uuid.uuid4()),p.get("max_modifiers",16)))
            elif method=="repair.particle_settings":
                if not args.allow_repair:raise ValueError("repair disabled")
                from aether_perception.particle_repair import repair_settings
                p=r.get("params")
                if not isinstance(p,dict):raise ValueError("invalid particle settings params")
                emit(rid,True,result=repair_settings(api._object(p),api.SESSION_ID,p.get("system_name"),p.get("expected_signature"),p.get("property_name"),p.get("old"),p.get("new"),p.get("max_delta")))
            elif method=="repair.edit_shape_key":
                if not args.allow_repair:raise ValueError("repair disabled")
                from aether_perception.shape_repair import repair
                p=r.get("params")
                if not isinstance(p,dict):raise ValueError("invalid shape repair params")
                emit(rid,True,result=repair(api._object(p),api.SESSION_ID,p.get("key_name"),p.get("expected_topology_signature"),p.get("expected_shape_signature"),p.get("changes"),p.get("max_displacement_world")))
            elif method=="repair.pack_image":
                if not args.allow_repair:raise ValueError("repair disabled")
                from perception_image_pack import pack_image,PackVerificationError
                p=r.get("params")
                if not isinstance(p,dict):raise ValueError("invalid image pack params")
                try:
                    result=pack_image(api._object(p),p.get("slot"),p.get("node_name"),p.get("expected_signature"),p.get("confirm_pack"))
                except PackVerificationError:
                    tainted=True;raise
                emit(rid,True,result=result)
            elif method=="repair.edit_image_pixels":
                if not args.allow_repair:raise ValueError("repair disabled")
                from aether_perception.image_repair import edit_image_pixels
                p=r.get("params")
                if not isinstance(p,dict):raise ValueError("invalid image params")
                emit(rid,True,result=edit_image_pixels(api._object(p),api.SESSION_ID,p.get("slot"),p.get("node_name"),p.get("expected_signature"),p.get("changes"),p.get("max_delta")))
            elif method=="repair.set_material_socket":
                if not args.allow_repair:raise ValueError("repair disabled")
                from aether_perception.material_repair import set_material_socket
                p=r.get("params")
                if not isinstance(p,dict):raise ValueError("invalid material params")
                emit(rid,True,result=set_material_socket(api._object(p),api.SESSION_ID,p.get("slot"),p.get("node_name"),p.get("socket_identifier"),p.get("expected_signature"),p.get("old"),p.get("new"),p.get("max_delta")))
            elif method=="repair.move_component":
                if not args.allow_repair:raise ValueError("repair disabled")
                from aether_perception.repair_component import move_component
                p=r.get("params")
                if not isinstance(p,dict):raise ValueError("invalid component params")
                emit(rid,True,result=move_component(api._object(p),api.SESSION_ID,p.get("expected_topology_signature"),p.get("expected_position_signature"),p.get("component_id"),p.get("expected_vertex_count"),p.get("world_delta"),p.get("max_displacement_world")))
            elif method=="repair.move_source_strands":
                if not args.allow_repair:raise ValueError("repair disabled")
                from aether_perception.repair_curves import move_source_strands
                p=r.get("params")
                if not isinstance(p,dict):raise ValueError("invalid strand repair params")
                emit(rid,True,result=move_source_strands(api._object(p),api.SESSION_ID,p.get("expected_topology_signature"),p.get("expected_position_signature"),p.get("changes"),p.get("max_displacement_world")))
            elif method=="repair.move_source_vertices":
                if not args.allow_repair:raise ValueError("repair disabled")
                from aether_perception.repair import move_source_vertices
                p=r.get("params")
                if not isinstance(p,dict):raise ValueError("invalid repair params")
                result=move_source_vertices(api._object(p),api.SESSION_ID,p.get("expected_topology_signature"),p.get("expected_position_signature"),p.get("changes"),p.get("max_displacement_world"))
                emit(rid,True,result=result)
            elif method=="export.copy":
                if not args.allow_repair:raise ValueError("copy export disabled in read-only session")
                from perception_export import export_copy
                emit(rid,True,result=export_copy(r.get("output_path")))
            elif method=="close":
                emit(rid,True,ack="close");return
            else:raise ValueError("unknown method")
        except Exception as exc:
            emit(rid,False,error=str(exc)[:2048] or type(exc).__name__)
if __name__=="__main__":main()
