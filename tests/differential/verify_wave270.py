"""Wave 270 differential parity verifier for Blender 5.2.2 LTS Geometry Nodes:
`BlurAttribute`, `FieldAverage` (Mean/Median), `FieldMinAndMax`, `FieldVariance` (StdDev/Variance),
and `AccumulateField` (Leading/Trailing/Total) with non-trivial `Group ID`s.
"""
import json
import math
import os
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXPECTED_HASH = "d13f752e3b9c"

BODY = r"""
import bpy, json, pathlib
assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
D = pathlib.Path(__file__).parent
bpy.ops.wm.read_factory_settings(use_empty=True)

# 8-vertex cube mesh with custom point attributes `val`, `grp`, `wt`
verts = [
    (-1,-1,-1),(1,-1,-1),(1,1,-1),(-1,1,-1),
    (-1,-1, 1),(1,-1, 1),(1,1, 1),(-1,1, 1),
]
faces = [
    (0,3,2,1),(4,5,6,7),(0,1,5,4),(1,2,6,5),(2,3,7,6),(3,0,4,7)
]
values = [1.5, -2.0, 4.25, 0.75, 10.0, 3.0, -0.5, 6.5]
groups = [0, 1, 0, 1, 0, 0, 1, 1]
weights = [0.5, 0.8, 1.0, 0.25, 0.6, 0.9, 0.4, 0.75]

me = bpy.data.meshes.new("W270")
me.from_pydata(verts, [], faces)
me.update()
for nm, ty, arr in [("val", "FLOAT", values), ("wt", "FLOAT", weights), ("grp", "INT", groups)]:
    a = me.attributes.new(nm, ty, "POINT")
    a.data.foreach_set("value", arr)

ob = bpy.data.objects.new("W270", me)
bpy.context.scene.collection.objects.link(ob)

g = bpy.data.node_groups.new("GN", "GeometryNodeTree")
g.interface.new_socket("Geometry", in_out="INPUT", socket_type="NodeSocketGeometry")
g.interface.new_socket("Geometry", in_out="OUTPUT", socket_type="NodeSocketGeometry")
ob.modifiers.new("GN", "NODES").node_group = g
gi = g.nodes.new("NodeGroupInput")
go = g.nodes.new("NodeGroupOutput")

def named(nm, ty):
    n = g.nodes.new("GeometryNodeInputNamedAttribute")
    n.data_type = ty
    n.inputs["Name"].default_value = nm
    return n.outputs["Attribute"]

v_s = named("val", "FLOAT")
w_s = named("wt", "FLOAT")
g_s = named("grp", "INT")

cur = gi.outputs["Geometry"]
def store(geom, sock, nm):
    st = g.nodes.new("GeometryNodeStoreNamedAttribute")
    st.data_type = "FLOAT"; st.domain = "POINT"
    st.inputs["Name"].default_value = nm
    g.links.new(geom, st.inputs["Geometry"])
    g.links.new(sock, st.inputs["Value"])
    return st.outputs["Geometry"]

bn = g.nodes.new("GeometryNodeBlurAttribute"); bn.data_type = "FLOAT"
g.links.new(v_s, bn.inputs["Value"])
bn.inputs["Iterations"].default_value = 3
g.links.new(w_s, bn.inputs["Weight"])
cur = store(cur, bn.outputs["Value"], "out_blur_3")

fa = g.nodes.new("GeometryNodeFieldAverage"); fa.data_type = "FLOAT"; fa.domain = "POINT"
g.links.new(v_s, fa.inputs["Value"]); g.links.new(g_s, fa.inputs["Group Index"])
cur = store(cur, fa.outputs["Mean"], "out_avg_mean")
cur = store(cur, fa.outputs["Median"], "out_avg_median")

fm = g.nodes.new("GeometryNodeFieldMinAndMax"); fm.data_type = "FLOAT"; fm.domain = "POINT"
g.links.new(v_s, fm.inputs["Value"]); g.links.new(g_s, fm.inputs["Group Index"])
cur = store(cur, fm.outputs["Min"], "out_min_val")
cur = store(cur, fm.outputs["Max"], "out_max_val")

fv = g.nodes.new("GeometryNodeFieldVariance"); fv.data_type = "FLOAT"; fv.domain = "POINT"
g.links.new(v_s, fv.inputs["Value"]); g.links.new(g_s, fv.inputs["Group Index"])
cur = store(cur, fv.outputs["Standard Deviation"], "out_std_dev")
cur = store(cur, fv.outputs["Variance"], "out_variance")

ac = g.nodes.new("GeometryNodeAccumulateField"); ac.data_type = "FLOAT"; ac.domain = "POINT"
g.links.new(v_s, ac.inputs["Value"]); g.links.new(g_s, ac.inputs["Group Index"])
cur = store(cur, ac.outputs["Leading"], "out_acc_leading")
cur = store(cur, ac.outputs["Trailing"], "out_acc_trailing")
cur = store(cur, ac.outputs["Total"], "out_acc_total")

g.links.new(cur, go.inputs["Geometry"])
ev = ob.evaluated_get(bpy.context.evaluated_depsgraph_get())
em = ev.to_mesh()
out = {}
for k in ["blur_3","avg_mean","avg_median","min_val","max_val","std_dev","variance","acc_leading","acc_trailing","acc_total"]:
    a = em.attributes["out_" + k]
    out[k] = [float(d.value) for d in a.data]
ev.to_mesh_clear()

(D / "inputs.json").write_text(json.dumps({"verts": verts, "faces": faces, "values": values, "groups": groups, "weights": weights}), encoding="utf-8")
(D / "reference.json").write_text(json.dumps(out, allow_nan=False), encoding="utf-8")
"""

def main():
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w270_fs_") as td:
        d = Path(td)
        sc = d / "probe.py"; sc.write_text(BODY, encoding="utf-8")
        subprocess.run(
            [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(sc)],
            env=dict(os.environ, TEMP=str(d), TMP=str(d)), cwd=ROOT, check=True,
        )
        inputs = json.loads((d / "inputs.json").read_text(encoding="utf-8"))
        ref = json.loads((d / "reference.json").read_text(encoding="utf-8"))

    env = dict(os.environ, CARGO_NET_OFFLINE="true", TMP=str(ROOT / "tests"), TEMP=str(ROOT / "tests"))
    if (ROOT / "target/cargo-home/registry").exists():
        env["CARGO_HOME"] = str(ROOT / "target/cargo-home")
    proc = subprocess.run(
        ["cargo", "run", "--offline", "--quiet", "-p", "aether_nodes", "--example", "wave270_field_stats"],
        input=json.dumps(inputs), capture_output=True, text=True, encoding="utf-8", cwd=ROOT, env=env, check=True,
    )
    rust = json.loads(proc.stdout)

    cases = {}
    for k in ref:
        err = max(abs(a - b) for a, b in zip(rust[k], ref[k]))
        tol = 1e-5
        ok = math.isfinite(err) and err <= tol
        row = {"pass": ok, "max_abs_error": err, "tolerance": tol}
        if not ok:
            row["rust"] = rust[k]
            row["blender"] = ref[k]
        cases[k] = row

    passed = sum(int(r["pass"]) for r in cases.values())
    failed = len(cases) - passed
    report = {"wave": 270, "blender": "5.2.2 LTS", "hash": EXPECTED_HASH, "passed": passed, "failed": failed, "cases": cases}
    (ROOT / "mapping/wave270_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, r in cases.items() if not r["pass"]]
    print(f"wave270: {passed}/{len(cases)} PASS, {failed} FAIL {fails}")
    raise SystemExit(0 if failed == 0 else 1)

if __name__ == "__main__":
    main()
