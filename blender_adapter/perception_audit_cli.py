"""Explicit helper for local Rust geometry audit; no raw geometry sent to AI.
Invoked by trusted workspace bridge with two temporary paths and read-only input.
"""
import json,pathlib,sys
sys.path.insert(0,str(pathlib.Path(__file__).resolve().parent))
import bpy
from aether_perception.audit_input import write_audit_input,audit_input
import uuid
def main():
    args=sys.argv[sys.argv.index("--")+1:]
    if len(args)!=2:raise ValueError("spec and output paths required")
    p=pathlib.Path(args[0]);out=pathlib.Path(args[1])
    if p.stat().st_size>65536:raise ValueError("audit spec too large")
    spec=json.loads(p.read_text(encoding="utf-8-sig"))
    if not isinstance(spec,dict):raise ValueError("spec object required")
    bpy.context.view_layer.update()
    if "pair" in spec:
        names=spec["pair"]
        if not isinstance(names,list) or len(names)!=2 or names[0]==names[1] or any(not isinstance(n,str) for n in names):raise ValueError("two distinct object names required")
        objects=[bpy.context.scene.objects.get(n) for n in names]
        if any(o is None for o in objects):raise ValueError("pair object not found")
        snapshot=str(uuid.uuid4())
        pair=[audit_input(o,spec.get("stage","evaluated"),False,snapshot) for o in objects]
        with out.open("x",encoding="utf-8") as f:json.dump({"a":pair[0],"b":pair[1]},f,allow_nan=False,separators=(",",":"))
        result={"snapshot_id":snapshot,"pair":names}
    else:
        if not isinstance(spec.get("object_name"),str):raise ValueError("explicit object_name required")
        obj=bpy.context.scene.objects.get(spec["object_name"])
        if obj is None:raise ValueError("object not found")
        result=write_audit_input(obj,out,spec.get("stage","source"),spec.get("expect_closed",False))
    print(json.dumps(result))
if __name__=="__main__":main()
