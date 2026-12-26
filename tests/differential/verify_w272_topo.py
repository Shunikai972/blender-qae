"""Wave 272 Lot A differential parity verifier against Blender 5.2.2 LTS Geometry Nodes.
Tests all 18 mesh topology, material, smoothing, scale-elements, and geometry-edit nodes.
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

# Asymmetric 8-vertex hexahedron (non-degenerate diagonals for Triangulate)
verts = [
    [-1.0, -1.0, -1.0],
    [ 1.2, -1.0, -1.0],
    [ 1.4,  1.3, -0.8],
    [-1.0,  1.0, -1.1],
    [-1.1, -0.9,  1.0],
    [ 1.0, -1.1,  1.1],
    [ 1.1,  1.2,  1.5],
    [-1.0,  1.1,  0.9],
]
faces = [
    [0, 3, 2, 1],
    [4, 5, 6, 7],
    [0, 1, 5, 4],
    [1, 2, 6, 5],
    [2, 3, 7, 6],
    [3, 0, 4, 7],
]
mat_a = bpy.data.materials.new("MatA")
mat_b = bpy.data.materials.new("MatB")
mat_c = bpy.data.materials.new("MatC")
mat_d = bpy.data.materials.new("MatD")

def make_obj(name):
    me = bpy.data.meshes.new(name)
    me.from_pydata(verts, [], faces)
    me.materials.append(mat_a)
    me.materials.append(mat_b)
    me.update()
    n_f = len(me.polygons)
    n_e = len(me.edges)
    n_c = len(me.loops)
    n_v = len(me.vertices)
    mis = [0, 1, 0, 1, 1, 0]
    sf = [False, True, False, True, False, True]
    se = [(i % 3 == 1) for i in range(n_e)]
    ew = [float(((i * 7) % 13) - 5) * 0.35 for i in range(n_e)]
    cw = [float(((i * 5) % 11) - 4) * 0.4 for i in range(n_c)]
    for nm, ty, dom, arr in [
        ("material_index", "INT", "FACE", mis),
        ("sharp_face", "BOOLEAN", "FACE", sf),
        ("sharp_edge", "BOOLEAN", "EDGE", se),
        ("ew", "FLOAT", "EDGE", ew),
        ("cw", "FLOAT", "CORNER", cw),
        ("esel", "BOOLEAN", "EDGE", [(i % 3 == 0) for i in range(n_e)]),
        ("fsel", "BOOLEAN", "FACE", [(i % 2 == 0) for i in range(n_f)]),
        ("psel", "BOOLEAN", "POINT", [(i % 2 == 0) for i in range(n_v)]),
        ("sc_fsel", "BOOLEAN", "FACE", [True, False, True, False, False, False]),
        ("sc_fscale", "FLOAT", "FACE", [0.5, 1.0, 2.0, 1.0, 1.0, 1.0]),
        ("sc_esel", "BOOLEAN", "EDGE", [(i == 0 or i == 6) for i in range(n_e)]),
        ("d_psel", "BOOLEAN", "POINT", [(i == 0 or i == 6) for i in range(n_v)]),
        ("d_esel", "BOOLEAN", "EDGE", [(i < 2) for i in range(n_e)]),
        ("d_fsel", "BOOLEAN", "FACE", [(i == 0 or i == 3) for i in range(n_f)]),
        ("sm_fval", "BOOLEAN", "FACE", [(i % 2 == 1) for i in range(n_f)]),
        ("sm_eval", "BOOLEAN", "EDGE", [(i % 2 == 0) for i in range(n_e)]),
    ]:
        a = me.attributes.get(nm) or me.attributes.new(nm, ty, dom)
        a.data.foreach_set("value", arr)
    ob = bpy.data.objects.new(name, me)
    bpy.context.scene.collection.objects.link(ob)
    return ob

def eval_gn(name, build):
    ob = make_obj(name)
    g = bpy.data.node_groups.new("GN_" + name, "GeometryNodeTree")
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
        "vert_count": len(me.vertices),
        "edge_count": len(me.edges),
        "face_count": len(me.polygons),
        "corner_count": len(me.loops),
        "verts": [[float(c) for c in v.co] for v in me.vertices],
        "sorted_verts": sorted([[float(c) for c in v.co] for v in me.vertices], key=lambda p: (p[0], p[1], p[2])),
        "edges": [[int(e.vertices[0]), int(e.vertices[1])] for e in me.edges],
        "faces": [[int(i) for i in p.vertices] for p in me.polygons],
        "face_arities": sorted(len(p.vertices) for p in me.polygons),
        "materials": [m.name if m else "" for m in me.materials],
        "attrs": {},
    }
    if "material_index" in me.attributes:
        res["material_indices"] = [int(d.value) for d in me.attributes["material_index"].data]
    else:
        res["material_indices"] = [0] * len(me.polygons)
    if "sharp_face" in me.attributes:
        res["shade_smooth"] = [not bool(d.value) for d in me.attributes["sharp_face"].data]
    else:
        res["shade_smooth"] = [True] * len(me.polygons)
    if "sharp_edge" in me.attributes:
        res["edge_smooth"] = [not bool(d.value) for d in me.attributes["sharp_edge"].data]
    else:
        res["edge_smooth"] = [True] * len(me.edges)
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

def named(g, nm, ty):
    n = g.nodes.new("GeometryNodeInputNamedAttribute")
    n.data_type = ty
    n.inputs["Name"].default_value = nm
    return n.outputs["Attribute"]

def store(g, geom, sock, nm, ty, dom):
    st = g.nodes.new("GeometryNodeStoreNamedAttribute")
    st.data_type = ty; st.domain = dom
    st.inputs["Name"].default_value = nm
    g.links.new(geom, st.inputs["Geometry"])
    g.links.new(sock, st.inputs["Value"])
    return st.outputs["Geometry"]

base_ob = make_obj("base")
base_me = base_ob.data
inputs = {
    "mesh": {
        "verts": verts,
        "edges": [[int(e.vertices[0]), int(e.vertices[1])] for e in base_me.edges],
        "faces": faces,
        "materials": [m.name for m in base_me.materials],
        "material_indices": [0, 1, 0, 1, 1, 0],
        "sharp_face": [False, True, False, True, False, True],
        "sharp_edge": [(i % 3 == 1) for i in range(len(base_me.edges))],
    },
    "edge_weights": [float(((i * 7) % 13) - 5) * 0.35 for i in range(len(base_me.edges))],
    "corner_weights": [float(((i * 5) % 11) - 4) * 0.4 for i in range(len(base_me.loops))],
}
(D / "inputs.json").write_text(json.dumps(inputs), encoding="utf-8")

# Topology + attribute queries in one modifier
def build_queries(g, geo):
    cur = geo
    eov0 = g.nodes.new("GeometryNodeEdgesOfVertex")
    cur = store(g, cur, eov0.outputs["Edge Index"], "out_eov_def", "INT", "POINT")
    cur = store(g, cur, eov0.outputs["Total"], "out_eov_tot", "INT", "POINT")
    eovw = g.nodes.new("GeometryNodeEdgesOfVertex")
    eovw.inputs["Sort Index"].default_value = -1
    g.links.new(named(g, "ew", "FLOAT"), eovw.inputs["Weights"])
    cur = store(g, cur, eovw.outputs["Edge Index"], "out_eov_wt", "INT", "POINT")

    ev = g.nodes.new("GeometryNodeInputMeshEdgeVertices")
    cur = store(g, cur, ev.outputs["Vertex Index 1"], "out_ev1", "INT", "EDGE")
    cur = store(g, cur, ev.outputs["Vertex Index 2"], "out_ev2", "INT", "EDGE")
    cur = store(g, cur, ev.outputs["Position 1"], "out_ep1", "FLOAT_VECTOR", "EDGE")
    cur = store(g, cur, ev.outputs["Position 2"], "out_ep2", "FLOAT_VECTOR", "EDGE")

    coe0 = g.nodes.new("GeometryNodeCornersOfEdge")
    cur = store(g, cur, coe0.outputs["Corner Index"], "out_coe_def", "INT", "EDGE")
    cur = store(g, cur, coe0.outputs["Total"], "out_coe_tot", "INT", "EDGE")
    coew = g.nodes.new("GeometryNodeCornersOfEdge")
    coew.inputs["Sort Index"].default_value = 1
    g.links.new(named(g, "cw", "FLOAT"), coew.inputs["Weights"])
    cur = store(g, cur, coew.outputs["Corner Index"], "out_coe_wt", "INT", "EDGE")

    eoc = g.nodes.new("GeometryNodeEdgesOfCorner")
    cur = store(g, cur, eoc.outputs["Next Edge Index"], "out_eoc_next", "INT", "CORNER")
    cur = store(g, cur, eoc.outputs["Previous Edge Index"], "out_eoc_prev", "INT", "CORNER")

    oc1 = g.nodes.new("GeometryNodeOffsetCornerInFace"); oc1.inputs["Offset"].default_value = 1
    cur = store(g, cur, oc1.outputs["Corner Index"], "out_oc_p1", "INT", "CORNER")
    oc2 = g.nodes.new("GeometryNodeOffsetCornerInFace"); oc2.inputs["Offset"].default_value = -2
    cur = store(g, cur, oc2.outputs["Corner Index"], "out_oc_m2", "INT", "CORNER")

    es = g.nodes.new("GeometryNodeInputEdgeSmooth")
    cur = store(g, cur, es.outputs["Smooth"], "out_edge_smooth", "BOOLEAN", "EDGE")
    ss = g.nodes.new("GeometryNodeInputShadeSmooth")
    cur = store(g, cur, ss.outputs["Smooth"], "out_shade_smooth", "BOOLEAN", "FACE")
    mi = g.nodes.new("GeometryNodeInputMaterialIndex")
    cur = store(g, cur, mi.outputs["Material Index"], "out_mat_idx", "INT", "FACE")
    ms = g.nodes.new("GeometryNodeMaterialSelection"); ms.inputs["Material"].default_value = mat_b
    cur = store(g, cur, ms.outputs["Selection"], "out_mat_sel", "BOOLEAN", "FACE")
    return cur

q = eval_gn("queries", build_queries)

def build_set_mat(g, geo):
    n = g.nodes.new("GeometryNodeSetMaterial")
    n.inputs["Material"].default_value = mat_c
    g.links.new(geo, n.inputs["Geometry"])
    g.links.new(named(g, "fsel", "BOOLEAN"), n.inputs["Selection"])
    return n.outputs["Geometry"]
sm_res = eval_gn("set_mat", build_set_mat)

def build_rep_mat(g, geo):
    s = build_set_mat(g, geo)
    n = g.nodes.new("GeometryNodeReplaceMaterial")
    n.inputs["Old"].default_value = mat_b
    n.inputs["New"].default_value = mat_d
    g.links.new(s, n.inputs["Geometry"])
    return n.outputs["Geometry"]
rm_res = eval_gn("rep_mat", build_rep_mat)

def build_split(g, geo):
    n = g.nodes.new("GeometryNodeSplitEdges")
    g.links.new(geo, n.inputs["Mesh"])
    g.links.new(named(g, "esel", "BOOLEAN"), n.inputs["Selection"])
    return n.outputs["Mesh"]
sp_res = eval_gn("split", build_split)

def build_flip(g, geo):
    n = g.nodes.new("GeometryNodeFlipFaces")
    g.links.new(geo, n.inputs["Mesh"])
    g.links.new(named(g, "fsel", "BOOLEAN"), n.inputs["Selection"])
    return n.outputs["Mesh"]
fl_res = eval_gn("flip", build_flip)

def build_tri(method):
    def fn(g, geo):
        n = g.nodes.new("GeometryNodeTriangulate")
        n.inputs["Quad Method"].default_value = method
        g.links.new(geo, n.inputs["Mesh"])
        return n.outputs["Mesh"]
    return fn
tr_short = eval_gn("tri_short", build_tri("Shortest Diagonal"))
tr_fixed = eval_gn("tri_fixed", build_tri("Fixed"))

def build_scale(dom, mode, sel_nm, axis=None):
    def fn(g, geo):
        n = g.nodes.new("GeometryNodeScaleElements")
        n.domain = dom
        n.inputs["Scale Mode"].default_value = mode
        g.links.new(geo, n.inputs["Geometry"])
        g.links.new(named(g, sel_nm, "BOOLEAN"), n.inputs["Selection"])
        if dom == "FACE":
            g.links.new(named(g, "sc_fscale", "FLOAT"), n.inputs["Scale"])
        else:
            n.inputs["Scale"].default_value = 0.4
        if axis is not None:
            n.inputs["Axis"].default_value = axis
        return n.outputs["Geometry"]
    return fn
sc_fu = eval_gn("sc_fu", build_scale("FACE", "Uniform", "sc_fsel"))
sc_fa = eval_gn("sc_fa", build_scale("FACE", "Single Axis", "sc_fsel", (1.0, 0.5, -0.25)))
sc_eu = eval_gn("sc_eu", build_scale("EDGE", "Uniform", "sc_esel"))

def build_sss(g, geo):
    nf = g.nodes.new("GeometryNodeSetShadeSmooth"); nf.domain = "FACE"
    g.links.new(geo, nf.inputs["Geometry"])
    g.links.new(named(g, "sm_fval", "BOOLEAN"), nf.inputs["Shade Smooth"])
    ne = g.nodes.new("GeometryNodeSetShadeSmooth"); ne.domain = "EDGE"
    g.links.new(nf.outputs["Geometry"], ne.inputs["Geometry"])
    g.links.new(named(g, "sm_eval", "BOOLEAN"), ne.inputs["Shade Smooth"])
    return ne.outputs["Geometry"]
sss_res = eval_gn("sss", build_sss)

def build_spos(g, geo):
    n = g.nodes.new("GeometryNodeSetPosition")
    n.inputs["Offset"].default_value = (0.25, -0.5, 1.25)
    g.links.new(geo, n.inputs["Geometry"])
    g.links.new(named(g, "psel", "BOOLEAN"), n.inputs["Selection"])
    return n.outputs["Geometry"]
spos_res = eval_gn("spos", build_spos)

def build_del(dom, mode, sel_nm):
    def fn(g, geo):
        n = g.nodes.new("GeometryNodeDeleteGeometry")
        n.domain = dom; n.mode = mode
        g.links.new(geo, n.inputs["Geometry"])
        g.links.new(named(g, sel_nm, "BOOLEAN"), n.inputs["Selection"])
        return n.outputs["Geometry"]
    return fn
del_pt = eval_gn("del_pt", build_del("POINT", "ALL", "d_psel"))
del_edge = eval_gn("del_edge", build_del("EDGE", "EDGE_FACE", "d_esel"))
del_fo = eval_gn("del_fo", build_del("FACE", "ONLY_FACE", "d_fsel"))
del_fa = eval_gn("del_fa", build_del("FACE", "ALL", "d_fsel"))

out = {
    "edges_of_vertex_default": q["attrs"]["out_eov_def"],
    "edges_of_vertex_total": q["attrs"]["out_eov_tot"],
    "edges_of_vertex_weighted": q["attrs"]["out_eov_wt"],
    "edge_vert_1": q["attrs"]["out_ev1"],
    "edge_vert_2": q["attrs"]["out_ev2"],
    "edge_pos_1": q["attrs"]["out_ep1"],
    "edge_pos_2": q["attrs"]["out_ep2"],
    "corners_of_edge_default": q["attrs"]["out_coe_def"],
    "corners_of_edge_total": q["attrs"]["out_coe_tot"],
    "corners_of_edge_weighted": q["attrs"]["out_coe_wt"],
    "edges_of_corner_next": q["attrs"]["out_eoc_next"],
    "edges_of_corner_prev": q["attrs"]["out_eoc_prev"],
    "offset_corner_plus1": q["attrs"]["out_oc_p1"],
    "offset_corner_minus2": q["attrs"]["out_oc_m2"],
    "input_edge_smooth": q["attrs"]["out_edge_smooth"],
    "input_shade_smooth": q["attrs"]["out_shade_smooth"],
    "input_material_index": q["attrs"]["out_mat_idx"],
    "material_selection_matb": q["attrs"]["out_mat_sel"],
    "set_material": sm_res,
    "replace_material": rm_res,
    "split_edges": sp_res,
    "flip_faces": {"verts": fl_res["verts"], "faces": fl_res["faces"]},
    "triangulate_short": tr_short,
    "triangulate_fixed": {"face_count": tr_fixed["face_count"], "faces": tr_fixed["faces"]},
    "scale_face_uniform": sc_fu,
    "scale_face_axis": sc_fa,
    "scale_edge_uniform": sc_eu,
    "set_shade_smooth": {"shade_smooth": sss_res["shade_smooth"], "edge_smooth": sss_res["edge_smooth"]},
    "set_position": spos_res,
    "delete_point_all": del_pt,
    "delete_edge_edge_face": del_edge,
    "delete_face_only_face": del_fo,
    "delete_face_all": del_fa,
}
(D / "reference.json").write_text(json.dumps(out, allow_nan=False), encoding="utf-8")
"""

def max_err(a, b):
    if isinstance(a, bool) or isinstance(b, bool):
        return 0.0 if a == b else math.inf
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return abs(float(a) - float(b))
    if isinstance(a, str) or isinstance(b, str):
        return 0.0 if a == b else math.inf
    if isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        return max((max_err(x, y) for x, y in zip(a, b)), default=0.0)
    return 0.0 if a == b else math.inf

def main():
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w272_topo_") as td:
        d = Path(td)
        sc = d / "probe.py"
        sc.write_text(BODY, encoding="utf-8")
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
        ["cargo", "run", "--offline", "--quiet", "--target-dir", "target/sub_nodes", "-p", "aether_nodes", "--example", "w272_topo"],
        input=json.dumps(inputs), capture_output=True, text=True, encoding="utf-8", cwd=ROOT, env=env,
    )
    if proc.returncode != 0:
        print("CARGO STDERR:", proc.stderr)
        raise SystemExit(proc.returncode)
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

    for k in [
        "edges_of_vertex_default", "edges_of_vertex_total", "edges_of_vertex_weighted",
        "edge_vert_1", "edge_vert_2",
        "corners_of_edge_default", "corners_of_edge_total", "corners_of_edge_weighted",
        "edges_of_corner_next", "edges_of_corner_prev",
        "offset_corner_plus1", "offset_corner_minus2",
        "input_edge_smooth", "input_shade_smooth", "input_material_index", "material_selection_matb",
    ]:
        check(k, rust[k], ref[k], 0)
    check("edge_pos_1", rust["edge_pos_1"], ref["edge_pos_1"], 1e-5)
    check("edge_pos_2", rust["edge_pos_2"], ref["edge_pos_2"], 1e-5)

    for k in ["set_material", "replace_material"]:
        check(f"{k}.materials", rust[k]["materials"], ref[k]["materials"], 0)
        check(f"{k}.material_indices", rust[k]["material_indices"], ref[k]["material_indices"], 0)
        check(f"{k}.counts", [rust[k]["vert_count"], rust[k]["edge_count"], rust[k]["face_count"]],
              [ref[k]["vert_count"], ref[k]["edge_count"], ref[k]["face_count"]], 0)

    for k in ["split_edges", "triangulate_short", "scale_face_uniform", "scale_face_axis", "scale_edge_uniform",
              "set_position", "delete_point_all", "delete_edge_edge_face", "delete_face_only_face", "delete_face_all"]:
        check(f"{k}.counts", [rust[k]["vert_count"], rust[k]["edge_count"], rust[k]["face_count"]],
              [ref[k]["vert_count"], ref[k]["edge_count"], ref[k]["face_count"]], 0)
        check(f"{k}.sorted_verts", rust[k]["sorted_verts"], ref[k]["sorted_verts"], 1e-5)
        check(f"{k}.face_arities", rust[k]["face_arities"], ref[k]["face_arities"], 0)

    check("flip_faces.verts", rust["flip_faces"]["verts"], ref["flip_faces"]["verts"], 1e-5)
    check("flip_faces.faces", rust["flip_faces"]["faces"], ref["flip_faces"]["faces"], 0)
    check("triangulate_fixed.face_count", rust["triangulate_fixed"]["face_count"], ref["triangulate_fixed"]["face_count"], 0)
    check("triangulate_fixed.faces", sorted(tuple(sorted(f)) for f in rust["triangulate_fixed"]["faces"]),
          sorted(tuple(sorted(f)) for f in ref["triangulate_fixed"]["faces"]), 0)
    check("set_shade_smooth.shade_smooth", rust["set_shade_smooth"]["shade_smooth"], ref["set_shade_smooth"]["shade_smooth"], 0)
    check("set_shade_smooth.edge_smooth", rust["set_shade_smooth"]["edge_smooth"], ref["set_shade_smooth"]["edge_smooth"], 0)

    passed = sum(int(r["pass"]) for r in cases.values())
    failed = len(cases) - passed
    report = {
        "wave": "272_topo",
        "blender": "5.2.2 LTS",
        "hash": EXPECTED_HASH,
        "passed": passed,
        "failed": failed,
        "nodes": [
            "GeometryNodeEdgesOfVertex", "GeometryNodeInputMeshEdgeVertices", "GeometryNodeCornersOfEdge",
            "GeometryNodeEdgesOfCorner", "GeometryNodeOffsetCornerInFace", "GeometryNodeInputEdgeSmooth",
            "GeometryNodeInputShadeSmooth", "GeometryNodeInputMaterialIndex", "GeometryNodeMaterialSelection",
            "GeometryNodeSetMaterial", "GeometryNodeReplaceMaterial", "GeometryNodeSplitEdges",
            "GeometryNodeFlipFaces", "GeometryNodeTriangulate", "GeometryNodeScaleElements",
            "GeometryNodeSetShadeSmooth", "GeometryNodeSetPosition", "GeometryNodeDeleteGeometry",
        ],
        "cases": cases,
    }
    (ROOT / "mapping/w272_topo_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, r in cases.items() if not r["pass"]]
    print(f"w272_topo: {passed}/{len(cases)} PASS, {failed} FAIL {fails}")
    for k in fails[:10]:
        print(f"  FAIL {k}: err={cases[k]['max_abs_error']} rust={str(cases[k].get('rust'))[:140]} blender={str(cases[k].get('blender'))[:140]}")
    raise SystemExit(0 if failed == 0 else 1)

if __name__ == "__main__":
    main()
