"""Wave 263 differential parity verifier against Blender 5.2.2 LTS Geometry Nodes.
Tests real modifier-evaluated GeometryNode* curves, BoundBox, ConvexHull, DualMesh,
and mesh topology queries.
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

BLENDER_SCRIPT = r"""
import bpy, json, pathlib, bmesh
from mathutils import Vector

assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
D = pathlib.Path(__file__).parent

def clear():
    bpy.ops.wm.read_factory_settings(use_empty=True)

def eval_gn(obj, build):
    g = bpy.data.node_groups.new("probe", "GeometryNodeTree")
    g.interface.new_socket(name="Geometry", in_out="INPUT", socket_type="NodeSocketGeometry")
    g.interface.new_socket(name="Geometry", in_out="OUTPUT", socket_type="NodeSocketGeometry")
    mod = obj.modifiers.new("GN", "NODES")
    mod.node_group = g
    gi = g.nodes.new("NodeGroupInput")
    go = g.nodes.new("NodeGroupOutput")
    out_sock = build(g, gi.outputs["Geometry"])
    g.links.new(out_sock, go.inputs["Geometry"])
    ev = obj.evaluated_get(bpy.context.evaluated_depsgraph_get())
    me = ev.to_mesh()
    verts = [[float(c) for c in v.co] for v in me.vertices]
    edges = [[int(e.vertices[0]), int(e.vertices[1])] for e in me.edges]
    faces = [[int(i) for i in p.vertices] for p in me.polygons]
    areas = [float(p.area) for p in me.polygons]
    attrs = {}
    for a in me.attributes:
        if a.name.startswith("chk_"):
            if a.data_type == "FLOAT_VECTOR":
                attrs[a.name] = [[float(x) for x in d.vector] for d in a.data]
            elif a.data_type in ("INT", "BOOLEAN"):
                attrs[a.name] = [int(d.value) if a.data_type == "INT" else bool(d.value) for d in a.data]
            else:
                attrs[a.name] = [float(d.value) for d in a.data]
    ev.to_mesh_clear()
    return {"verts": verts, "edges": edges, "faces": faces, "areas": areas, "attrs": attrs}

def make_mesh_obj(name, verts, faces):
    me = bpy.data.meshes.new(name)
    me.from_pydata(verts, [], faces)
    me.update()
    ob = bpy.data.objects.new(name, me)
    bpy.context.scene.collection.objects.link(ob)
    return ob

def signed_volume(verts, faces):
    vol = 0.0
    for f in faces:
        p0 = Vector(verts[f[0]])
        for i in range(1, len(f) - 1):
            p1 = Vector(verts[f[i]])
            p2 = Vector(verts[f[i + 1]])
            vol += p0.dot(p1.cross(p2)) / 6.0
    return abs(vol)

def summarize(res):
    vs = sorted(res["verts"], key=lambda p: (p[0], p[1], p[2]))
    arities = sorted(len(f) for f in res["faces"])
    areas = sorted(res["areas"])
    mn = [min(p[k] for p in res["verts"]) for k in range(3)]
    mx = [max(p[k] for p in res["verts"]) for k in range(3)]
    return {
        "vert_count": len(res["verts"]),
        "edge_count": len(res["edges"]),
        "face_count": len(res["faces"]),
        "sorted_verts": vs,
        "face_arities": arities,
        "face_areas_sorted": areas,
        "surface_area": sum(res["areas"]),
        "abs_volume": signed_volume(res["verts"], res["faces"]),
        "bounds_min": mn,
        "bounds_max": mx,
    }

def curve_len(verts, edges):
    s = 0.0
    for a, b in edges:
        va = Vector(verts[a]); vb = Vector(verts[b])
        s += (vb - va).length
    return float(s)

def capture(g, geom, sock, name, dtype, domain):
    st = g.nodes.new("GeometryNodeStoreNamedAttribute")
    st.data_type = dtype
    st.domain = domain
    st.inputs["Name"].default_value = name
    g.links.new(geom, st.inputs["Geometry"])
    g.links.new(sock, st.inputs["Value"])
    return st.outputs["Geometry"]

clear()
# Base asymmetric mesh (unit cube with one corner displaced + interior point for convex hull)
asym_verts = [
    [-1.0, -1.0, -1.0],
    [ 1.0, -1.0, -1.0],
    [ 1.3,  1.2, -1.0],
    [-1.0,  1.0, -1.0],
    [-1.0, -1.0,  1.0],
    [ 1.0, -1.0,  1.0],
    [ 1.0,  1.0,  1.4],
    [-1.0,  1.0,  1.0],
]
asym_faces = [
    [0, 3, 2, 1],
    [4, 5, 6, 7],
    [0, 1, 5, 4],
    [1, 2, 6, 5],
    [2, 3, 7, 6],
    [3, 0, 4, 7],
]
box_verts = [
    [-0.5, -0.5, -0.5], [0.5, -0.5, -0.5], [0.5, 0.5, -0.5], [-0.5, 0.5, -0.5],
    [-0.5, -0.5,  0.5], [0.5, -0.5,  0.5], [0.5, 0.5,  0.5], [-0.5, 0.5,  0.5],
]
box_faces = asym_faces
two_verts = box_verts + [[v[0] + 5.0, v[1], v[2]] for v in box_verts]
two_faces = box_faces + [[i + 8 for i in f] for f in box_faces]

def export_input(verts, faces):
    me = bpy.data.meshes.new("tmp")
    me.from_pydata(verts, [], faces)
    me.update()
    res = {
        "verts": [[float(c) for c in v.co] for v in me.vertices],
        "edges": [[int(e.vertices[0]), int(e.vertices[1])] for e in me.edges],
        "faces": [[int(i) for i in p.vertices] for p in me.polygons],
    }
    bpy.data.meshes.remove(me)
    return res

inputs = {
    "asym_mesh": export_input(asym_verts, asym_faces),
    "box_mesh": export_input(box_verts, box_faces),
    "two_islands": export_input(two_verts, two_faces),
}
(D / "inputs.json").write_text(json.dumps(inputs), encoding="utf-8")

out = {}

# 1. CurveQuadraticBezier
ob = make_mesh_obj("qb", [(0,0,0)], [])
def build_qb(g, _):
    n = g.nodes.new("GeometryNodeCurveQuadraticBezier")
    n.inputs["Resolution"].default_value = 12
    n.inputs["Start"].default_value = (-1.5, -0.25, 0.5)
    n.inputs["Middle"].default_value = (0.25, 2.0, -0.5)
    n.inputs["End"].default_value = (2.0, 0.5, 1.25)
    cm = g.nodes.new("GeometryNodeCurveToMesh")
    g.links.new(n.outputs["Curve"], cm.inputs["Curve"])
    return cm.outputs["Mesh"]
r = eval_gn(ob, build_qb)
out["curve_quadratic_bezier"] = {"verts": r["verts"], "length": curve_len(r["verts"], r["edges"])}

# 2. CurveSpiral
ob = make_mesh_obj("sp", [(0,0,0)], [])
def build_sp(g, _):
    n = g.nodes.new("GeometryNodeCurveSpiral")
    n.inputs["Resolution"].default_value = 17
    n.inputs["Rotations"].default_value = 1.5
    n.inputs["Start Radius"].default_value = 0.5
    n.inputs["End Radius"].default_value = 1.75
    n.inputs["Height"].default_value = 2.5
    cm = g.nodes.new("GeometryNodeCurveToMesh")
    g.links.new(n.outputs["Curve"], cm.inputs["Curve"])
    return cm.outputs["Mesh"]
r = eval_gn(ob, build_sp)
out["curve_spiral"] = {"verts": r["verts"], "length": curve_len(r["verts"], r["edges"])}

# 3. CurveStar
ob = make_mesh_obj("st", [(0,0,0)], [])
def build_st(g, _):
    n = g.nodes.new("GeometryNodeCurveStar")
    n.inputs["Points"].default_value = 5
    n.inputs["Inner Radius"].default_value = 0.75
    n.inputs["Outer Radius"].default_value = 2.25
    n.inputs["Twist"].default_value = 0.0
    cm = g.nodes.new("GeometryNodeCurveToMesh")
    g.links.new(n.outputs["Curve"], cm.inputs["Curve"])
    return cm.outputs["Mesh"]
r = eval_gn(ob, build_st)
out["curve_star"] = {"verts": r["verts"], "length": curve_len(r["verts"], r["edges"])}

# 4. BoundBox
ob = make_mesh_obj("bb", asym_verts, asym_faces)
r = eval_gn(ob, lambda g, geo: (lambda n: (g.links.new(geo, n.inputs["Geometry"]), n.outputs["Bounding Box"])[1])(g.nodes.new("GeometryNodeBoundBox")))
out["bound_box"] = summarize(r)

# 5. ConvexHull
ob = make_mesh_obj("ch", asym_verts, asym_faces)
r = eval_gn(ob, lambda g, geo: (lambda n: (g.links.new(geo, n.inputs["Geometry"]), n.outputs["Convex Hull"])[1])(g.nodes.new("GeometryNodeConvexHull")))
out["convex_hull"] = summarize(r)

# 6. DualMesh on box
ob = make_mesh_obj("dm", box_verts, box_faces)
r = eval_gn(ob, lambda g, geo: (lambda n: (g.links.new(geo, n.inputs["Mesh"]), n.outputs["Dual Mesh"])[1])(g.nodes.new("GeometryNodeDualMesh")))
out["dual_mesh_box"] = summarize(r)

# 7. Mesh topology queries on asym
ob = make_mesh_obj("topo", asym_verts, asym_faces)
def build_topo(g, geo):
    cur = geo
    vn = g.nodes.new("GeometryNodeInputMeshVertexNeighbors")
    cur = capture(g, cur, vn.outputs["Vertex Count"], "chk_vn", "INT", "POINT")
    cv = g.nodes.new("GeometryNodeCornersOfVertex")
    cur = capture(g, cur, cv.outputs["Total"], "chk_cv", "INT", "POINT")
    fn = g.nodes.new("GeometryNodeInputMeshFaceNeighbors")
    cur = capture(g, cur, fn.outputs["Vertex Count"], "chk_fn_verts", "INT", "FACE")
    fp = g.nodes.new("GeometryNodeInputMeshFaceIsPlanar")
    fp.inputs["Threshold"].default_value = 1e-4
    cur = capture(g, cur, fp.outputs["Planar"], "chk_fp", "BOOLEAN", "FACE")
    cf = g.nodes.new("GeometryNodeCornersOfFace")
    cur = capture(g, cur, cf.outputs["Total"], "chk_cf", "INT", "FACE")
    fa = g.nodes.new("GeometryNodeInputMeshFaceArea")
    cur = capture(g, cur, fa.outputs["Area"], "chk_fa", "FLOAT", "FACE")
    fc = g.nodes.new("GeometryNodeFaceOfCorner")
    cur = capture(g, cur, fc.outputs["Face Index"], "chk_fc", "INT", "CORNER")
    vc = g.nodes.new("GeometryNodeVertexOfCorner")
    cur = capture(g, cur, vc.outputs["Vertex Index"], "chk_vc", "INT", "CORNER")
    en = g.nodes.new("GeometryNodeInputMeshEdgeNeighbors")
    cur = capture(g, cur, en.outputs["Face Count"], "chk_en", "INT", "EDGE")
    ea = g.nodes.new("GeometryNodeInputMeshEdgeAngle")
    cur = capture(g, cur, ea.outputs["Unsigned Angle"], "chk_ea", "FLOAT", "EDGE")
    return cur
r = eval_gn(ob, build_topo)
ob2 = make_mesh_obj("isl", two_verts, two_faces)
r2 = eval_gn(ob2, lambda g, geo: capture(g, geo, g.nodes.new("GeometryNodeInputMeshIsland").outputs["Island Count"], "chk_isl", "INT", "FACE"))
out["topology"] = {
    "vertex_neighbors": r["attrs"]["chk_vn"],
    "corners_of_vertex": r["attrs"]["chk_cv"],
    "face_is_planar": r["attrs"]["chk_fp"],
    "corners_of_face": r["attrs"]["chk_cf"],
    "face_of_corner": r["attrs"]["chk_fc"],
    "vert_of_corner": r["attrs"]["chk_vc"],
    "edge_neighbors_sorted": sorted(r["attrs"]["chk_en"]),
    "edge_angles_sorted": sorted(r["attrs"]["chk_ea"]),
    "total_face_area": sum(r["attrs"]["chk_fa"]),
    "island_count": int(r2["attrs"]["chk_isl"][0]),
}
(D / "reference.json").write_text(json.dumps(out, allow_nan=False), encoding="utf-8")
"""

def max_err(a, b):
    if isinstance(a, bool) or isinstance(b, bool):
        return 0.0 if a == b else math.inf
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return abs(float(a) - float(b))
    if isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        return max((max_err(x, y) for x, y in zip(a, b)), default=0.0)
    return 0.0 if a == b else math.inf

def main():
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w263_gn_") as td:
        d = Path(td)
        script = d / "probe.py"
        script.write_text(BLENDER_SCRIPT, encoding="utf-8")
        subprocess.run(
            [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(script)],
            env=dict(os.environ, TEMP=str(d), TMP=str(d)),
            cwd=ROOT,
            check=True,
        )
        ref = json.loads((d / "reference.json").read_text(encoding="utf-8"))
        inputs = json.loads((d / "inputs.json").read_text(encoding="utf-8"))

    env = dict(os.environ, CARGO_NET_OFFLINE="true", TMP=str(ROOT / "tests"), TEMP=str(ROOT / "tests"))
    if (ROOT / "target/cargo-home/registry").exists():
        env["CARGO_HOME"] = str(ROOT / "target/cargo-home")
    proc = subprocess.run(
        ["cargo", "run", "--offline", "--quiet", "-p", "aether_nodes", "--example", "wave263_geonodes"],
        input=json.dumps(inputs),
        capture_output=True,
        text=True,
        encoding="utf-8",
        cwd=ROOT,
        env=env,
        check=True,
    )
    rust = json.loads(proc.stdout)

    cases = {}
    def check(name, a, b, tol):
        err = max_err(a, b)
        ok = math.isfinite(err) and err <= tol
        row = {"pass": ok, "max_abs_error": err if math.isfinite(err) else None, "tolerance": tol}
        if not ok:
            row["rust"] = a
            row["blender"] = b
        cases[name] = row

    check("curve_quadratic_bezier_verts", rust["curve_quadratic_bezier"]["verts"], ref["curve_quadratic_bezier"]["verts"], 1e-5)
    check("curve_quadratic_bezier_len", rust["curve_quadratic_bezier"]["length"], ref["curve_quadratic_bezier"]["length"], 1e-5)
    check("curve_spiral_verts", rust["curve_spiral"]["verts"], ref["curve_spiral"]["verts"], 1e-5)
    check("curve_spiral_len", rust["curve_spiral"]["length"], ref["curve_spiral"]["length"], 1e-5)
    check("curve_star_verts", rust["curve_star"]["verts"], ref["curve_star"]["verts"], 1e-5)
    check("curve_star_len", rust["curve_star"]["length"], ref["curve_star"]["length"], 1e-5)

    for key in ("bound_box", "convex_hull", "dual_mesh_box"):
        for field, tol in [
            ("vert_count", 0), ("face_count", 0), ("face_arities", 0),
            ("sorted_verts", 1e-5), ("bounds_min", 1e-5), ("bounds_max", 1e-5),
            ("surface_area", 1e-4), ("abs_volume", 1e-4),
        ]:
            check(f"{key}.{field}", rust[key][field], ref[key][field], tol)

    for field, tol in [
        ("vertex_neighbors", 0),
        ("corners_of_vertex", 0),
        ("face_is_planar", 0),
        ("corners_of_face", 0),
        ("face_of_corner", 0),
        ("vert_of_corner", 0),
        ("edge_neighbors_sorted", 0),
        ("edge_angles_sorted", 1e-5),
        ("total_face_area", 1e-5),
        ("island_count", 0),
    ]:
        check(f"topology.{field}", rust["topology"][field], ref["topology"][field], tol)

    passed = sum(int(r["pass"]) for r in cases.values())
    failed = len(cases) - passed
    report = {
        "wave": 263,
        "blender": "5.2.2 LTS",
        "hash": EXPECTED_HASH,
        "passed": passed,
        "failed": failed,
        "cases": cases,
    }
    (ROOT / "mapping/wave263_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, r in cases.items() if not r["pass"]]
    print(f"wave263: {passed}/{len(cases)} PASS, {failed} FAIL {fails}")
    for k in fails[:8]:
        print(f"  FAIL {k}: err={cases[k]['max_abs_error']} rust={str(cases[k].get('rust'))[:120]} blender={str(cases[k].get('blender'))[:120]}")
    raise SystemExit(0 if failed == 0 else 1)

if __name__ == "__main__":
    main()
