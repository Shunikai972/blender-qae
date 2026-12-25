"""Wave 78 differential verification against live Blender 5.2.2 LTS:
1) GeometryNodeConvexHull (3D incremental hull vs bmesh.ops.convex_hull: volume & surface area).
2) NodeReroute (INTERNAL) & NodeGroupInput (GENERAL) passthrough parity in real GeometryNodeTree.
Writes `mapping/wave78_parity_report.json`.
"""
import json, os, subprocess, sys
from live_blender import live
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def main():
    cargo_exe = os.path.join(os.path.expanduser("~"), ".cargo", "bin", "cargo.exe")
    if not os.path.exists(cargo_exe):
        cargo_exe = "cargo"
    env = os.environ.copy()
    env["PATH"] = os.path.dirname(cargo_exe) + os.pathsep + env.get("PATH", "")

    raw = subprocess.check_output(
        [cargo_exe, "run", "-p", "aether_cli", "--quiet", "--", "wave78-nodes-check"],
        cwd=ROOT, env=env, text=True,
    ).strip()
    rs = json.loads(raw)

    bl = live("""
import bpy, bmesh, json
bm = bmesh.new()
pts = [
    (-1,-1,-1),(1,-1,-1),(1,1,-1),(-1,1,-1),
    (-1,-1,1),(1,-1,1),(1,1,1),(-1,1,1),
    (0,0,0),(0.2,-0.3,0.1),
]
for p in pts:
    bm.verts.new(p)
bmesh.ops.convex_hull(bm, input=bm.verts)
bm.faces.ensure_lookup_table()
vol = bm.calc_volume()
area = sum(f.calc_area() for f in bm.faces)
bm.verts.index_update()
hv = len({v.index for f in bm.faces for v in f.verts})
bm.free()

# Make both socket values observable as evaluated vertex coordinates.
ng = bpy.data.node_groups.new("W78Test", "GeometryNodeTree")
ng.interface.new_socket(name="Geometry", in_out="INPUT", socket_type="NodeSocketGeometry")
val = ng.interface.new_socket(name="Val", in_out="INPUT", socket_type="NodeSocketFloat")
ng.interface.new_socket(name="Geometry", in_out="OUTPUT", socket_type="NodeSocketGeometry")
rr = ng.nodes.new("NodeReroute")
gi = ng.nodes.new("NodeGroupInput")
go = ng.nodes.new("NodeGroupOutput")
xyz = ng.nodes.new("ShaderNodeCombineXYZ")
tr = ng.nodes.new("GeometryNodeTransform")
ng.links.new(gi.outputs["Val"], rr.inputs[0])
ng.links.new(rr.outputs[0], xyz.inputs["X"])
ng.links.new(gi.outputs["Val"], xyz.inputs["Y"])
ng.links.new(xyz.outputs[0], tr.inputs["Translation"])
ng.links.new(gi.outputs["Geometry"], tr.inputs["Geometry"])
ng.links.new(tr.outputs["Geometry"], go.inputs["Geometry"])
me = bpy.data.meshes.new("Probe")
me.from_pydata([(0,0,0)], [], [])
obj = bpy.data.objects.new("Probe", me)
bpy.context.scene.collection.objects.link(obj)
mod = obj.modifiers.new("Nodes","NODES")
val.default_value = 42.5
mod.node_group = ng
ev = obj.evaluated_get(bpy.context.evaluated_depsgraph_get())
x, y, _ = ev.data.vertices[0].co
print("RESULT:" + json.dumps({"hull_v": hv, "hull_vol": vol, "hull_area": area, "reroute": x, "group_in": y}))
""")

    d_vol = abs(rs["hull_vol"] - bl["hull_vol"])
    d_area = abs(rs["hull_area"] - bl["hull_area"])
    checks = [
        {
            "name": "geometry_convex_hull_3d_blender",
            "passed": rs["hull_v"] == bl["hull_v"] and d_vol < 1e-6 and d_area < 1e-6,
            "d_vol": d_vol,
            "d_area": d_area,
            "hull_v": rs["hull_v"],
        },
        {
            "name": "nodes_category_internal_reroute_parity",
            "passed": bl["reroute"] == 42.5 and abs(rs["reroute"] - bl["reroute"]) < 1e-12,
            "value": rs["reroute"], "blender": bl["reroute"],
        },
        {
            "name": "nodes_category_general_group_parity",
            "passed": bl["group_in"] == 42.5 and abs(rs["group_in"] - bl["group_in"]) < 1e-12,
            "value": rs["group_in"], "blender": bl["group_in"],
        },
    ]
    report = {
        "wave": 78,
        "passed": sum(1 for c in checks if c["passed"]),
        "failed": sum(1 for c in checks if not c["passed"]),
        "checks": checks,
    }
    rep_path = ROOT / "mapping" / "wave78_parity_report.json"
    rep_path.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(f"WAVE78 PARITY: {report['passed']}/{len(checks)} PASS -> {rep_path}")
    for c in checks:
        print(f"  [{'PASS' if c['passed'] else 'FAIL'}] {c['name']}")
    sys.exit(0 if report["failed"] == 0 else 1)


if __name__ == "__main__":
    main()
