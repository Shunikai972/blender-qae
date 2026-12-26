import json, math, os, pathlib, subprocess, sys, tempfile
from codex_common import ROOT, blender, HASH

SCENES = ["xy", "yz", "tilt", "reverse"]
CACHES = ["normal", "empty", "wrong"]
EXPECTED = {(s, c) for s in SCENES for c in CACHES}
KEYS = {"scene", "cache", "p", "f", "area", "euler"}
DISTANCE_TOLERANCE = 1e-6
AREA_TOLERANCE = 1e-5
REF = r"""
import bpy,bmesh
bpy.ops.wm.read_factory_settings(use_empty=True)
base=[(0,0,0),(4,0,0),(4,4,0),(3,4,0),(3,1,0),(1,1,0),(1,4,0),(0,4,0)]
out["result"]=[]
for scene in ["xy","yz","tilt","reverse"]:
 verts=[[10.-z,y-3.,x+7.] if scene=="yz" else [x,(3.*y-4.*z)/5.,(4.*y+3.*z)/5.] if scene=="tilt" else [x,y,z] for x,y,z in base]
 face=list(range(8));face=face[::-1] if scene=="reverse" else face
 origin,normal={"yz":([10.,-1.,7.],[0.,1.,0.]),"tilt":([0.,1.2,1.6],[0.,.6,.8])}.get(scene,([0.,2.,0.],[0.,1.,0.]))
 for cache in ["normal","empty","wrong"]:
  m=bpy.data.meshes.new(scene+cache);m.from_pydata(verts,[],[face]);m.update()
  bm=bmesh.new();bm.from_mesh(m)
  bmesh.ops.bisect_plane(bm,geom=list(bm.verts)+list(bm.edges)+list(bm.faces),dist=1e-8,plane_co=origin,plane_no=normal)
  bm.verts.index_update();bm.verts.ensure_lookup_table();bm.edges.ensure_lookup_table();bm.faces.ensure_lookup_table()
  out["result"].append(dict(scene=scene,cache=cache,p=[list(v.co) for v in bm.verts],f=[[v.index for v in f.verts] for f in bm.faces],area=sum(f.calc_area() for f in bm.faces),euler=len(bm.verts)-len(bm.edges)+len(bm.faces)))
  bm.free()
"""
def finite_json_number(text):
    value = float(text)
    if not math.isfinite(value): raise ValueError("nonfinite JSON number")
    return value

def index_rows(rows):
    table, duplicates = {}, set()
    for row in rows:
        key = (row["scene"], row["cache"])
        if key in table: duplicates.add(key)
        else: table[key] = row
    return table, duplicates

def point_match(a, b):
    try:
        if any(len(p) != 3 or not all(math.isfinite(v) for v in p) for p in a + b):
            return None, None, "invalid coordinates"
    except (TypeError, ValueError, OverflowError):
        return None, None, "invalid coordinates"
    if len(a) != len(b): return None, None, "point count"
    distances = [[math.dist(x, y) for y in b] for x in a]
    candidates = [[j for j, d in enumerate(row) if d <= DISTANCE_TOLERANCE] for row in distances]
    solutions = []
    def search(left, used, mapping, farthest):
        if len(solutions) > 1: return
        if not left:
            solutions.append((mapping.copy(), farthest)); return
        i = min(left, key=lambda k: sum(j not in used for j in candidates[k]))
        for j in candidates[i]:
            if j not in used:
                mapping[i] = j
                search([k for k in left if k != i], used | {j}, mapping, max(farthest, distances[i][j]))
                del mapping[i]
    search(list(range(len(a))), set(), {}, 0.0)
    if len(solutions) != 1: return None, None, "no unique point bijection"
    return solutions[0][0], solutions[0][1], None

def canonical(cycle):
    cycle = tuple(cycle)
    if not cycle: return ()
    return min(q[i:] + q[:i] for q in (cycle, cycle[::-1]) for i in range(len(cycle)))

def face_signature(faces, mapping=None):
    try:
        return sorted(canonical(tuple(mapping[i] for i in f) if mapping is not None else f) for f in faces)
    except (IndexError, TypeError):
        return None

def evaluate(native, reference):
    errors, max_distance, area_error = [], None, None
    if native is None or reference is None: return False, max_distance, area_error, ["missing case"]
    try:
        if set(native) != KEYS or set(reference) != KEYS: errors.append("object keys")
        if len(native["p"]) != 12 or len(reference["p"]) != 12: errors.append("point count != 12")
        if len(native["f"]) != 3 or len(reference["f"]) != 3: errors.append("face count != 3")
        mapping, max_distance, error = point_match(native["p"], reference["p"])
        if error: errors.append(error)
        area_error = abs(float(native["area"]) - float(reference["area"]))
        if not math.isfinite(area_error) or area_error > AREA_TOLERANCE:
            errors.append("area")
            if not math.isfinite(area_error): area_error = None
        if native["euler"] != 1 or reference["euler"] != 1: errors.append("euler")
        if mapping is not None and face_signature(native["f"], mapping) != face_signature(reference["f"]): errors.append("face cycles")
    except (KeyError, TypeError, ValueError, IndexError, OverflowError) as exc:
        errors.append(str(exc))
    return not errors, max_distance, area_error, errors

native_rows, reference_rows, global_errors = [], [], []
try:
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="mistral_knife_") as tmp:
        reference_rows = blender(pathlib.Path(tmp), REF)["result"]
except Exception as exc:
    global_errors.append("reference: " + str(exc))
try:
    subprocess.run(["cargo", "build", "--locked", "--offline", "-j1", "--target-dir", "target/mistral_supervisor/build", "-p", "aether_bmesh", "--example", "mistral_modal_knife"], cwd=ROOT, check=True)
    executable = ROOT / "target/mistral_supervisor/build/debug/examples" / ("mistral_modal_knife.exe" if os.name == "nt" else "mistral_modal_knife")
    output = subprocess.run([str(executable)], cwd=ROOT, check=True, capture_output=True, text=True, encoding="utf-8").stdout
    for line in output.splitlines():
        if line.strip():
            row = json.loads(line, parse_float=finite_json_number, parse_constant=finite_json_number)
            if not isinstance(row, dict) or set(row) != KEYS: raise ValueError("invalid native object")
            native_rows.append(row)
except Exception as exc:
    global_errors.append("native: " + str(exc))
native, native_duplicates = index_rows(native_rows)
reference, reference_duplicates = index_rows(reference_rows)
for label, rows, table, duplicates in [("native", native_rows, native, native_duplicates), ("reference", reference_rows, reference, reference_duplicates)]:
    if len(rows) != 12 or set(table) != EXPECTED or duplicates: global_errors.append(label + " case keys")
cases = []
for scene, cache in sorted(EXPECTED):
    key = (scene, cache)
    passed, distance, area_error, errors = evaluate(native.get(key), reference.get(key))
    if key in native_duplicates or key in reference_duplicates: passed, errors = False, errors + ["duplicate case"]
    cases.append({"scene": scene, "cache": cache, "pass": passed, "max_distance": distance, "area_error": area_error, "native": native.get(key), "reference": reference.get(key), "errors": errors})
passed = sum(case["pass"] for case in cases)
overall = passed == 12 and not global_errors
report = {"pass": overall, "cases": cases, "global_errors": global_errors, "native_count": len(native_rows), "reference_count": len(reference_rows), "passed": passed, "failed": 12 - passed, "reference_blender": "5.2.2 LTS", "reference_hash": HASH, "reference_cache": "all twelve reference runs use native valid Blender cache; empty/wrong variants only Rust", "tolerances": {"distance": DISTANCE_TOLERANCE, "area": AREA_TOLERANCE}}
(ROOT / "mapping/mistral_modal_knife_parity_report.json").write_text(json.dumps(report, indent=2, allow_nan=False), encoding="utf-8")
for case in cases: print(case["scene"], case["cache"], "PASS" if case["pass"] else "FAIL")
print("native=%d reference=%d passed=%d failed=%d" % (len(native_rows), len(reference_rows), passed, 12 - passed))
sys.exit(0 if overall else 1)
