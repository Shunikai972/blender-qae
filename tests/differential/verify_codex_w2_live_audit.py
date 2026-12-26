"""Read-only live actual JSON-RPC operator.describe audit on linked W2 example."""
from pathlib import Path
import sys
import collections,json,hashlib,subprocess
ROOT=Path(__file__).resolve().parents[2]
BIN=ROOT/"target/codex_w2_operators/debug/examples/codex_w2_operators.exe"
CAT=ROOT/"mapping/operators.json";STATIC=ROOT/"mapping/wave84_operator_audit.json"
REPORT=ROOT/"mapping/codex_w2_r6_live_operator_audit.json"
if "--codex-r11" in sys.argv:
    STATIC=ROOT/"mapping/codex_w2_r11_static_operator_audit.json"
    REPORT=ROOT/"mapping/codex_w2_r11_live_operator_audit.json"
def sha(p):
    with p.open("rb") as f:return hashlib.file_digest(f,"sha256").hexdigest()
def main():
    before=sha(BIN);mtime=BIN.stat().st_mtime_ns;catalog_sha=sha(CAT);static_sha=sha(STATIC)
    ids=sorted(x["idname"] for x in json.loads(CAT.read_text("utf8"))["runtime_operators"])
    assert len(ids)==len(set(ids))==2499
    run=subprocess.run([str(BIN)],cwd=ROOT,input=json.dumps({"operator_audit":ids}),capture_output=True,text=True,check=True)
    native=json.loads(run.stdout);assert len(native)==len(ids)
    assert (before,mtime,catalog_sha,static_sha)==(sha(BIN),BIN.stat().st_mtime_ns,sha(CAT),sha(STATIC))
    rows=[]
    for id,row in zip(ids,native):
        assert id==row["id"] and row["reply"]["isError"]==False
        v=row["reply"]["structuredContent"];assert v["operator"]["idname"]==id
        rows.append(dict(id=id,status=v["status"],routed=v["routed"],rust_native_available=v["rust_native_available"]))
    counts=dict(collections.Counter(r["status"] for r in rows))
    routed=sum(r["routed"] for r in rows);declared=sum(r["rust_native_available"] for r in rows)
    static=json.loads(STATIC.read_text("utf8"))
    ok=(counts=={"IMPLEMENTED":static["described_native"],"UNSUPPORTED":static["refused"],"DISCOVERED":static["missing"]}
        and routed==static["routed"] and declared==static["described_native"])
    REPORT.write_text(json.dumps(dict(reference="Pinned Blender operator RNA catalog, actual W2 MCP JSON-RPC operator.describe only",
        generated_from_example=True,probed=len(rows),native_binary_sha256=before,binary_mtime_ns=mtime,catalog_sha256=catalog_sha,
        static_audit_sha256=static_sha,description_counts=counts,routed=routed,described_native=declared,static_match=ok,
        limitations="Read-only actual AetherEngine.handle_jsonrpc tools/call; no operator.execute, no parity claim, distinct from installed CLI mcp-stdio audit.",
        operators=rows),indent=2)+"\n",encoding="utf8")
    print("LIVE description",counts,"routed",routed,"static_match",ok,"binary",before)
    return int(not ok)
if __name__=="__main__":raise SystemExit(main())

