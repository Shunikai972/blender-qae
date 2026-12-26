from pathlib import Path
import json, hashlib
from collections import Counter

ROOT = Path(__file__).resolve().parents[2]
def read(name):
    p = ROOT / name
    b = p.read_bytes()
    return json.loads(b), hashlib.sha256(b).hexdigest()
features, fsha = read("mapping/features.json")
operators, osha = read("mapping/operators.json")
matrix, msha = read("mapping/operator_behavior_matrix.json")
state_sha = hashlib.sha256((ROOT / "PROJECT_STATE.md").read_bytes()).hexdigest()
fids = [f["id"] for f in features]
oids = [o["idname"] for o in matrix["operators"]]
counts = Counter(o["status"] for o in matrix["operators"])
runtime = operators["runtime_operators"]
entries = list(runtime.values()) if isinstance(runtime, dict) else runtime
runtime_ids = None
if isinstance(entries, list) and all(isinstance(x, dict) and (isinstance(x.get("idname"), str) or isinstance(x.get("names"), str)) for x in entries):
    runtime_ids = {x["idname"] if isinstance(x.get("idname"), str) else x["names"] for x in entries}
runtime_report = {"schema": "idname_or_names_string" if runtime_ids is not None else "explicit_unrecognized", "type": type(runtime).__name__}
if runtime_ids is None:
    runtime_report["entries"] = entries
else:
    runtime_report.update(exact_set_match=runtime_ids == set(oids), missing_from_matrix=sorted(runtime_ids-set(oids)), missing_from_runtime=sorted(set(oids)-runtime_ids))
tested = [f for f in features if f["status"] == "TESTED"]
statuses = {"IMPLEMENTED_SANDBOXED_BPY", "INVENTORIED_UNROUTED", "REFUSED_EXPLICIT"}
unresolved = [{"id": o["idname"], "module": o["module"], "status": o["status"], "source": o.get("source", "mapping/operator_behavior_matrix.json")} for o in matrix["operators"] if o["status"] in statuses]
mismatches = []
if len(features) != 200 or len(set(fids)) != 200: mismatches.append("feature_ids")
if len(oids) != 2499 or len(set(oids)) != 2499: mismatches.append("matrix_operator_ids")
if len(tested) != 40: mismatches.append("tested_rows")
if matrix["total"] != len(oids) or matrix["counts"] != dict(counts): mismatches.append("matrix_counts")
for status, expected in {"IMPLEMENTED_AND_TESTED": 2176, "IMPLEMENTED_SANDBOXED_BPY":25, "INVENTORIED_UNROUTED": 60, "REFUSED_EXPLICIT": 238}.items():
    if counts[status] != expected: mismatches.append(f"{status}:{counts[status]}!={expected}")
if runtime_ids is None or runtime_ids != set(oids) or len(entries)!=2499: mismatches.append("runtime_set")
result = {"input_sha256": {"mapping/features.json": fsha, "mapping/operators.json": osha, "mapping/operator_behavior_matrix.json": msha, "PROJECT_STATE.md": state_sha}, "version_note": "matrix snapshot only; PROJECT_STATE.md not merged; implemented does not imply parity", "feature_ids": {"count": len(features), "unique": len(set(fids))}, "matrix_operator_ids": {"count": len(oids), "unique": len(set(oids))}, "matrix_counts": {"declared": matrix["counts"], "computed": dict(counts), "total": matrix["total"]}, "runtime": runtime_report, "tested_features": tested, "unresolved_ops": unresolved, "mismatches": mismatches, "output": "mapping/mistral_operator_gap_ledger.json"}
audit, asha = read("mapping/wave84_operator_audit.json")
result['input_sha256']['mapping/wave84_operator_audit.json']=asha
result['latest_route_audit']={k:audit[k] for k in ('runtime','routed','described_native','missing','refused','missing_ids','route_classification','unverified','fully_routed_modules','modules')}
if audit['runtime']!=len(oids) or audit['routed']+audit['missing']!=audit['runtime'] or audit['described_native']+audit['refused']!=audit['routed'] or len(set(audit['missing_ids']))!=audit['missing'] or len(audit['route_classification'])!=audit['refused'] or set(audit['missing_ids']) & set(audit['route_classification']) or not (set(audit['missing_ids'])|set(audit['route_classification'])) <= set(oids):mismatches.append('latest_audit_counts_or_ids')
result['latest_route_audit_note']='Newer route audit; routing and description are not equivalent to numerical behavioral parity. Old matrix remains unchanged.'
out = ROOT / "mapping/mistral_operator_gap_ledger.json"
out.write_text(json.dumps(result, indent=2, sort_keys=True) + "\n",encoding="utf8")
print(json.dumps({"output": "mapping/mistral_operator_gap_ledger.json", "sha256": hashlib.sha256(out.read_bytes()).hexdigest()}))

raise SystemExit(1 if mismatches else 0)
