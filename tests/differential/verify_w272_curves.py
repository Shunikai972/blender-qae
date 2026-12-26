"""Wave 272 Lot B differential parity verifier against Blender 5.2.2 LTS Geometry Nodes.
Tests all 18 curve nodes on open, cyclic, and multi-spline curves.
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

open_pts = [
    [-2.0, -1.0, 0.0],
    [-0.5,  1.2, 0.4],
    [ 1.2,  0.8, -0.3],
    [ 2.5, -0.6, 0.8],
    [ 4.0,  0.5, 0.2],
]
cyc_pts = [
    [-1.5, -1.5, 0.0],
    [ 1.5, -1.2, 0.2],
    [ 1.8,  1.4, -0.2],
    [-1.2,  1.6, 0.3],
]
outer_pts = [[-3.0, -3.0, 0.0], [3.0, -3.0, 0.0], [3.0, 3.0, 0.0], [-3.0, 3.0, 0.0]]
hole_pts = [[-1.0, -1.0, 0.0], [-1.0, 1.0, 0.0], [1.0, 1.0, 0.0], [1.0, -1.0, 0.0]]

def make_curve_obj(name, splines):
    cd = bpy.data.curves.new(name, "CURVE")
    cd.dimensions = "3D"
    for pts, cyclic, res in splines:
        sp = cd.splines.new("POLY")
        sp.points.add(len(pts) - 1)
        for i, p in enumerate(pts):
            sp.points[i].co = (p[0], p[1], p[2], 1.0)
        sp.use_cyclic_u = cyclic
        sp.resolution_u = res
    ob = bpy.data.objects.new(name, cd)
    bpy.context.scene.collection.objects.link(ob)
    return ob

def eval_gn_to_mesh(ob, build):
    g = bpy.data.node_groups.new("GN_" + ob.name, "GeometryNodeTree")
    g.interface.new_socket("Geometry", in_out="INPUT", socket_type="NodeSocketGeometry")
    g.interface.new_socket("Geometry", in_out="OUTPUT", socket_type="NodeSocketGeometry")
    ob.modifiers.new("GN", "NODES").node_group = g
    gi = g.nodes.new("NodeGroupInput")
    go = g.nodes.new("NodeGroupOutput")
    out_sock = build(g, gi.outputs["Geometry"])
    g.links.new(out_sock, go.inputs["Geometry"])
    ev = ob.evaluated_get(bpy.context.evaluated_depsgraph_get())
    me = ev.to_mesh()
    res = {
        "verts": [[float(c) for c in v.co] for v in me.vertices],
        "edges": [[int(e.vertices[0]), int(e.vertices[1])] for e in me.edges],
        "faces": [[int(i) for i in p.vertices] for p in me.polygons],
        "areas": [float(p.area) for p in me.polygons],
        "attrs": {},
    }
    for a in me.attributes:
        if a.name.startswith("out_"):
            if a.data_type == "FLOAT_VECTOR":
                res["attrs"][a.name] = [[float(x) for x in d.vector] for d in a.data]
            elif a.data_type == "BOOLEAN":
                res["attrs"][a.name] = [bool(d.value) for d in a.data]
            elif a.data_type == "INT":
                res["attrs"][a.name] = [int(d.value) for d in a.data]
            else:
                res["attrs"][a.name] = [float(d.value) for d in a.data]
    ev.to_mesh_clear()
    return res

def store(g, geom, sock, nm, ty, dom="POINT"):
    st = g.nodes.new("GeometryNodeStoreNamedAttribute")
    st.data_type = ty; st.domain = dom
    st.inputs["Name"].default_value = nm
    g.links.new(geom, st.inputs["Geometry"])
    g.links.new(sock, st.inputs["Value"])
    return st.outputs["Geometry"]

def curve_len_of(res):
    vs = res["verts"]
    s = 0.0
    for a, b in res["edges"]:
        pa, pb = vs[a], vs[b]
        s += ((pb[0]-pa[0])**2 + (pb[1]-pa[1])**2 + (pb[2]-pa[2])**2) ** 0.5
    return float(s)

# Query all curve fields on `two` (captured onto points/curves, then CurveToMesh/CurveToPoints to read!)
ob_two = make_curve_obj("two", [(open_pts, False, 8), (cyc_pts, True, 12)])
def build_two_queries(g, geo):
    cur = geo
    sl = g.nodes.new("GeometryNodeSplineLength")
    cur = store(g, cur, sl.outputs["Length"], "out_sp_len", "FLOAT", "CURVE")
    cur = store(g, cur, sl.outputs["Point Count"], "out_sp_cnt", "INT", "CURVE")

    sp = g.nodes.new("GeometryNodeSplineParameter")
    cur = store(g, cur, sp.outputs["Factor"], "out_pfac", "FLOAT", "POINT")
    cur = store(g, cur, sp.outputs["Length"], "out_plen", "FLOAT", "POINT")
    cur = store(g, cur, sp.outputs["Index"], "out_pidx", "INT", "POINT")

    sc = g.nodes.new("GeometryNodeInputSplineCyclic")
    cur = store(g, cur, sc.outputs["Cyclic"], "out_cyc", "BOOLEAN", "CURVE")
    # Set explicit curve-domain resolution attribute (POLY splines report 0 before SetSplineResolution in Blender 5.2.2)
    idx_n = g.nodes.new("GeometryNodeInputIndex")
    mul_n = g.nodes.new("FunctionNodeIntegerMath"); mul_n.operation = "MULTIPLY"
    g.links.new(idx_n.outputs["Index"], mul_n.inputs[0]); mul_n.inputs[1].default_value = 4
    add_n = g.nodes.new("FunctionNodeIntegerMath"); add_n.operation = "ADD"
    g.links.new(mul_n.outputs["Value"], add_n.inputs[0]); add_n.inputs[1].default_value = 8
    ssr = g.nodes.new("GeometryNodeSetSplineResolution")
    g.links.new(cur, ssr.inputs["Geometry"]); g.links.new(add_n.outputs["Value"], ssr.inputs["Resolution"])
    cur = ssr.outputs["Geometry"]
    sr = g.nodes.new("GeometryNodeInputSplineResolution")
    cur = store(g, cur, sr.outputs["Resolution"], "out_res", "INT", "CURVE")

    ep = g.nodes.new("GeometryNodeCurveEndpointSelection")
    ep.inputs["Start Size"].default_value = 1; ep.inputs["End Size"].default_value = 2
    cur = store(g, cur, ep.outputs["Selection"], "out_ep", "BOOLEAN", "POINT")

    cop = g.nodes.new("GeometryNodeCurveOfPoint")
    cur = store(g, cur, cop.outputs["Curve Index"], "out_cop_c", "INT", "POINT")
    cur = store(g, cur, cop.outputs["Index in Curve"], "out_cop_i", "INT", "POINT")

    poc = g.nodes.new("GeometryNodePointsOfCurve")
    poc.inputs["Sort Index"].default_value = 1
    cur = store(g, cur, poc.outputs["Total"], "out_poc_tot", "INT", "CURVE")
    cur = store(g, cur, poc.outputs["Point Index"], "out_poc_s1", "INT", "CURVE")

    op = g.nodes.new("GeometryNodeOffsetPointInCurve")
    op.inputs["Offset"].default_value = 2
    cur = store(g, cur, op.outputs["Point Index"], "out_opic_i", "INT", "POINT")
    cur = store(g, cur, op.outputs["Is Valid Offset"], "out_opic_ok", "BOOLEAN", "POINT")

    rad = g.nodes.new("GeometryNodeSetCurveRadius"); rad.inputs["Radius"].default_value = 0.35
    g.links.new(cur, rad.inputs["Curve"]); cur = rad.outputs["Curve"]
    tlt = g.nodes.new("GeometryNodeSetCurveTilt"); tlt.inputs["Tilt"].default_value = 0.75
    g.links.new(cur, tlt.inputs["Curve"]); cur = tlt.outputs["Curve"]
    ir = g.nodes.new("GeometryNodeInputRadius")
    it = g.nodes.new("GeometryNodeInputCurveTilt")
    cur = store(g, cur, ir.outputs["Radius"], "out_rad", "FLOAT", "POINT")
    cur = store(g, cur, it.outputs["Tilt"], "out_tilt", "FLOAT", "POINT")

    # Store CurveLength scalar on curve 0 via CurveLength
    cl = g.nodes.new("GeometryNodeCurveLength")
    g.links.new(cur, cl.inputs["Curve"])
    cur = store(g, cur, cl.outputs["Length"], "out_clen", "FLOAT", "CURVE")

    # Convert to mesh preserving point attributes (via CurveToPoints -> PointsToVertices)
    c2m = g.nodes.new("GeometryNodeCurveToMesh")
    g.links.new(cur, c2m.inputs["Curve"])
    return c2m.outputs["Mesh"]

q_two = eval_gn_to_mesh(ob_two, build_two_queries)
# Extract curve-domain attributes (CurveToMesh propagates CURVE attrs to POINT):
# open_pts has indices 0..5, cyc_pts has indices 5..9
c0, c1 = 0, len(open_pts)

# ReverseCurve (select curve 0 only)
ob_rev = make_curve_obj("rev", [(open_pts, False, 8), (cyc_pts, True, 12)])
def build_rev(g, geo):
    idx = g.nodes.new("GeometryNodeInputIndex")
    cmp = g.nodes.new("FunctionNodeCompare"); cmp.data_type = "INT"; cmp.operation = "EQUAL"
    g.links.new(idx.outputs["Index"], cmp.inputs["A"]); cmp.inputs["B"].default_value = 0
    rev = g.nodes.new("GeometryNodeReverseCurve")
    g.links.new(geo, rev.inputs["Curve"]); g.links.new(cmp.outputs["Result"], rev.inputs["Selection"])
    cm = g.nodes.new("GeometryNodeCurveToMesh"); g.links.new(rev.outputs["Curve"], cm.inputs["Curve"])
    return cm.outputs["Mesh"]
r_rev = eval_gn_to_mesh(ob_rev, build_rev)

# ResampleCurve COUNT & LENGTH
def eval_single(name, pts, cyc, build):
    ob = make_curve_obj(name, [(pts, cyc, 12)])
    return eval_gn_to_mesh(ob, build)

def build_res(mode, val):
    def fn(g, geo):
        n = g.nodes.new("GeometryNodeResampleCurve")
        n.inputs["Mode"].default_value = mode
        g.links.new(geo, n.inputs["Curve"])
        if mode == "Count": n.inputs["Count"].default_value = val
        elif mode == "Length": n.inputs["Length"].default_value = val
        cm = g.nodes.new("GeometryNodeCurveToMesh"); g.links.new(n.outputs["Curve"], cm.inputs["Curve"])
        return cm.outputs["Mesh"]
    return fn

r_rcnt = eval_single("rcnt", open_pts, False, build_res("Count", 7))
r_rlen = eval_single("rlen", open_pts, False, build_res("Length", 1.2))

def build_trim(mode, a, b):
    def fn(g, geo):
        n = g.nodes.new("GeometryNodeTrimCurve"); n.mode = mode
        g.links.new(geo, n.inputs["Curve"])
        if mode == "FACTOR":
            n.inputs["Start"].default_value = a; n.inputs["End"].default_value = b
        else:
            n.inputs[4].default_value = a; n.inputs[5].default_value = b
        cm = g.nodes.new("GeometryNodeCurveToMesh"); g.links.new(n.outputs["Curve"], cm.inputs["Curve"])
        return cm.outputs["Mesh"]
    return fn
r_tfac = eval_single("tfac", open_pts, False, build_trim("FACTOR", 0.2, 0.85))
r_tlen = eval_single("tlen", open_pts, False, build_trim("LENGTH", 0.5, 3.0))

def build_c2p(g, geo):
    n = g.nodes.new("GeometryNodeCurveToPoints"); n.mode = "COUNT"
    n.inputs["Count"].default_value = 6
    g.links.new(geo, n.inputs["Curve"])
    p = store(g, n.outputs["Points"], n.outputs["Tangent"], "out_tan", "FLOAT_VECTOR", "POINT")
    pv = g.nodes.new("GeometryNodePointsToVertices"); g.links.new(p, pv.inputs["Points"])
    return pv.outputs["Mesh"]
r_c2p = eval_single("c2p", open_pts, False, build_c2p)

ob_fill = make_curve_obj("fill", [(outer_pts, True, 1), (hole_pts, True, 1)])
def build_fill(g, geo):
    n = g.nodes.new("GeometryNodeFillCurve")
    n.inputs["Mode"].default_value = "Triangles"
    n.inputs["Fill Rule"].default_value = "Even-Odd"
    g.links.new(geo, n.inputs["Curve"])
    return n.outputs["Mesh"]
r_fill = eval_gn_to_mesh(ob_fill, build_fill)

def build_fillet(rad, cnt):
    def fn(g, geo):
        n = g.nodes.new("GeometryNodeFilletCurve")
        n.inputs["Mode"].default_value = "Poly"
        n.inputs["Radius"].default_value = rad
        n.inputs["Limit Radius"].default_value = True
        n.inputs["Count"].default_value = cnt
        g.links.new(geo, n.inputs["Curve"])
        cm = g.nodes.new("GeometryNodeCurveToMesh"); g.links.new(n.outputs["Curve"], cm.inputs["Curve"])
        return cm.outputs["Mesh"]
    return fn
r_fil_open = eval_single("filo", open_pts, False, build_fillet(0.4, 3))
r_fil_cyc = eval_single("filc", cyc_pts, True, build_fillet(0.5, 2))

def build_stype(ty):
    def fn(g, geo):
        n = g.nodes.new("GeometryNodeCurveSplineType"); n.spline_type = ty
        g.links.new(geo, n.inputs["Curve"])
        if ty == "BEZIER":
            sh = g.nodes.new("GeometryNodeCurveSetHandles"); sh.handle_type = "AUTO"
            g.links.new(n.outputs["Curve"], sh.inputs["Curve"])
            cur = sh.outputs["Curve"]
        else:
            cur = n.outputs["Curve"]
        cm = g.nodes.new("GeometryNodeCurveToMesh"); g.links.new(cur, cm.inputs["Curve"])
        return cm.outputs["Mesh"]
    return fn
r_st_bez = eval_single("stbez", open_pts, False, build_stype("BEZIER"))
r_st_cat = eval_single("stcat", open_pts, False, build_stype("CATMULL_ROM"))
r_st_poly = eval_single("stpoly", open_pts, False, build_stype("POLY"))

inputs = {"open_pts": open_pts, "cyc_pts": cyc_pts, "outer_pts": outer_pts, "hole_pts": hole_pts}
(D / "inputs.json").write_text(json.dumps(inputs), encoding="utf-8")

out = {
    "curve_length": float(q_two["attrs"]["out_clen"][c0]),
    "spline_length": [float(q_two["attrs"]["out_sp_len"][c0]), float(q_two["attrs"]["out_sp_len"][c1])],
    "spline_point_count": [int(q_two["attrs"]["out_sp_cnt"][c0]), int(q_two["attrs"]["out_sp_cnt"][c1])],
    "spline_param_factor": q_two["attrs"]["out_pfac"],
    "spline_param_length": q_two["attrs"]["out_plen"],
    "spline_param_index": q_two["attrs"]["out_pidx"],
    "spline_cyclic": [bool(q_two["attrs"]["out_cyc"][c0]), bool(q_two["attrs"]["out_cyc"][c1])],
    "spline_resolution": [int(q_two["attrs"]["out_res"][c0]), int(q_two["attrs"]["out_res"][c1])],
    "endpoint_selection": q_two["attrs"]["out_ep"],
    "curve_of_point_curve": q_two["attrs"]["out_cop_c"],
    "curve_of_point_local": q_two["attrs"]["out_cop_i"],
    "points_of_curve_total": [int(q_two["attrs"]["out_poc_tot"][c0]), int(q_two["attrs"]["out_poc_tot"][c1])],
    "points_of_curve_sort1": [int(q_two["attrs"]["out_poc_s1"][c0]), int(q_two["attrs"]["out_poc_s1"][c1])],
    "offset_point_idx": q_two["attrs"]["out_opic_i"],
    "offset_point_valid": q_two["attrs"]["out_opic_ok"],
    "reverse_curve_verts": r_rev["verts"],
    "set_radius": q_two["attrs"]["out_rad"],
    "set_tilt": q_two["attrs"]["out_tilt"],
    "resample_count_verts": r_rcnt["verts"],
    "resample_len_verts": r_rlen["verts"],
    "trim_factor_verts": r_tfac["verts"],
    "trim_factor_len": curve_len_of(r_tfac),
    "trim_length_verts": r_tlen["verts"],
    "trim_length_len": curve_len_of(r_tlen),
    "curve_to_points_pos": r_c2p["verts"],
    "curve_to_points_tan": r_c2p["attrs"]["out_tan"],
    "fill_curve_area": sum(r_fill["areas"]),
    "fill_curve_verts": len(r_fill["verts"]),
    "fillet_open_verts": r_fil_open["verts"],
    "fillet_cyc_verts": r_fil_cyc["verts"],
    "spline_type_bezier_len": curve_len_of(r_st_bez),
    "spline_type_catmull_len": curve_len_of(r_st_cat),
    "spline_type_poly_len": curve_len_of(r_st_poly),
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
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w272_curves_") as td:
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
        ["cargo", "run", "--offline", "--quiet", "--target-dir", "target/sub_nodes", "-p", "aether_nodes", "--example", "w272_curves"],
        input=json.dumps(inputs), capture_output=True, text=True, encoding="utf-8", cwd=ROOT, env=env,
    )
    if proc.returncode != 0:
        print("CARGO STDERR:", proc.stderr)
        raise SystemExit(proc.returncode)
    rust = json.loads(proc.stdout)

    cases = {}
    tols = {
        "spline_point_count": 0, "spline_param_index": 0, "spline_cyclic": 0, "spline_resolution": 0,
        "endpoint_selection": 0, "curve_of_point_curve": 0, "curve_of_point_local": 0,
        "points_of_curve_total": 0, "points_of_curve_sort1": 0, "offset_point_idx": 0, "offset_point_valid": 0,
        "fill_curve_verts": 0,
    }
    for k in ref:
        tol = tols.get(k, 1e-4 if "len" in k or "area" in k or "bezier" in k or "catmull" in k else 1e-4)
        err = max_err(rust[k], ref[k])
        ok = math.isfinite(err) and err <= tol
        row = {"pass": ok, "max_abs_error": err if math.isfinite(err) else None, "tolerance": tol}
        if not ok:
            row["rust"] = rust[k]
            row["blender"] = ref[k]
        cases[k] = row

    passed = sum(int(r["pass"]) for r in cases.values())
    failed = len(cases) - passed
    report = {
        "wave": "272_curves",
        "blender": "5.2.2 LTS",
        "hash": EXPECTED_HASH,
        "passed": passed,
        "failed": failed,
        "nodes": [
            "GeometryNodeCurveLength", "GeometryNodeSplineLength", "GeometryNodeSplineParameter",
            "GeometryNodeInputSplineCyclic", "GeometryNodeInputSplineResolution", "GeometryNodeCurveEndpointSelection",
            "GeometryNodeCurveOfPoint", "GeometryNodePointsOfCurve", "GeometryNodeOffsetPointInCurve",
            "GeometryNodeReverseCurve", "GeometryNodeSetCurveRadius", "GeometryNodeSetCurveTilt",
            "GeometryNodeResampleCurve", "GeometryNodeTrimCurve", "GeometryNodeCurveToPoints",
            "GeometryNodeFillCurve", "GeometryNodeFilletCurve", "GeometryNodeCurveSplineType",
        ],
        "cases": cases,
    }
    (ROOT / "mapping/w272_curves_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, r in cases.items() if not r["pass"]]
    print(f"w272_curves: {passed}/{len(cases)} PASS, {failed} FAIL {fails}")
    for k in fails[:10]:
        print(f"  FAIL {k}: err={cases[k]['max_abs_error']} rust={str(cases[k].get('rust'))[:140]} blender={str(cases[k].get('blender'))[:140]}")
    raise SystemExit(0 if failed == 0 else 1)

if __name__ == "__main__":
    main()
