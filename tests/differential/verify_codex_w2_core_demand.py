"""Native demand-controlled graph benchmark, not a Blender performance comparison.
The example asserts identical evaluated transforms and no unrequested world mesh."""
import json,pathlib,subprocess,hashlib,statistics
ROOT=pathlib.Path(__file__).resolve().parents[2]
EXE=ROOT/"target/codex_w2_core/debug/examples/codex_w2_demand.exe"
p=subprocess.run([str(EXE)],cwd=ROOT,capture_output=True,encoding="utf-8",check=True)
r=json.loads(p.stdout)
r["native_binary_sha256"]=hashlib.sha256(EXE.read_bytes()).hexdigest()
r["matrix_all_native_median_ratio"]=statistics.median(t["all_cold_ms"] for t in r["trials"])/statistics.median(t["matrix_only_cold_ms"] for t in r["trials"])
assert r["objects"]==64 and all(t["matrix_evaluations"]==64 and t["all_evaluations"]==256 for t in r["trials"])
(ROOT/"mapping/codex_w2_core_demand_report.json").write_text(json.dumps(r,indent=2),encoding="utf-8")
print("Demand native cold all/matrix median ratio",r["matrix_all_native_median_ratio"],"64 objects, exact transform equivalence (not Blender perf)")
