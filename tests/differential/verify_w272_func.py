"""Wave 272 Lot C differential parity verifier against Blender 5.2.2 LTS Geometry Nodes.
Tests 18 FunctionNode* + 5 GeometryNode* utility nodes via real modifier evaluation.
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
from mathutils import Matrix, Vector, Euler, Quaternion
assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
D = pathlib.Path(__file__).parent
bpy.ops.wm.read_factory_settings(use_empty=True)

ma = Matrix((
    (1.2, -0.3, 0.5, 2.0),
    (0.4, 0.9, -0.2, -1.5),
    (-0.1, 0.6, 1.3, 0.75),
    (0.0, 0.0, 0.0, 1.0),
))
mb = Matrix((
    (0.8, 0.5, -0.1, -0.4),
    (-0.2, 1.1, 0.3, 1.2),
    (0.4, -0.3, 0.7, -0.8),
    (0.0, 0.0, 0.0, 1.0),
))
mp = Matrix((
    (1.5, 0.0, 0.0, 0.5),
    (0.0, 1.2, 0.0, -0.25),
    (0.0, 0.0, -1.1, -0.2),
    (0.1, -0.2, -1.0, 0.5),
))
v0 = [1.3, -2.1, 0.7]
v1 = [-0.5, 1.8, 2.4]
e0 = [0.35, -0.6, 1.1]
e1 = [-0.4, 0.8, 0.25]
axis = [0.3, 0.8, -0.5]
quat = [0.7, -0.2, 0.5, 0.3]

def flat_m(m):
    return [float(m[r][c]) for r in range(4) for c in range(4)]

def make_combine_mat(g, m):
    cm = g.nodes.new("FunctionNodeCombineMatrix")
    for c in range(4):
        for r in range(4):
            cm.inputs[c * 4 + r].default_value = float(m[r][c])
    return cm.outputs["Matrix"]

def eval_scalar_node(build_out, ty, dom="POINT", verts=None, faces=None, attrs=None):
    if verts is None:
        verts = [[0.0, 0.0, 0.0]]
        faces = []
    me = bpy.data.meshes.new("m")
    me.from_pydata(verts, [], faces or [])
    me.update()
    if attrs:
        for nm, aty, adom, arr in attrs:
            a = me.attributes.new(nm, aty, adom)
            a.data.foreach_set("value", arr)
    ob = bpy.data.objects.new("o", me)
    bpy.context.scene.collection.objects.link(ob)
    g = bpy.data.node_groups.new("GN", "GeometryNodeTree")
    g.interface.new_socket("Geometry", in_out="INPUT", socket_type="NodeSocketGeometry")
    g.interface.new_socket("Geometry", in_out="OUTPUT", socket_type="NodeSocketGeometry")
    ob.modifiers.new("GN", "NODES").node_group = g
    gi = g.nodes.new("NodeGroupInput")
    go = g.nodes.new("NodeGroupOutput")
    sock = build_out(g, gi.outputs["Geometry"])
    st = g.nodes.new("GeometryNodeStoreNamedAttribute")
    st.data_type = ty; st.domain = dom
    st.inputs["Name"].default_value = "res"
    g.links.new(gi.outputs["Geometry"], st.inputs["Geometry"])
    g.links.new(sock, st.inputs["Value"])
    g.links.new(st.outputs["Geometry"], go.inputs["Geometry"])
    ev = ob.evaluated_get(bpy.context.evaluated_depsgraph_get())
    em = ev.to_mesh()
    a = em.attributes["res"]
    if ty == "FLOAT_VECTOR":
        res = [[float(x) for x in d.vector] for d in a.data]
    elif ty == "QUATERNION":
        res = [[float(x) for x in d.value] for d in a.data]
    elif ty == "FLOAT4X4":
        res = [flat_m(d.value) for d in a.data]
    elif ty == "BOOLEAN":
        res = [bool(d.value) for d in a.data]
    elif ty == "INT":
        res = [int(d.value) for d in a.data]
    else:
        res = [float(d.value) for d in a.data]
    ev.to_mesh_clear()
    bpy.data.objects.remove(ob, do_unlink=True)
    return res

def eval_one(build_out, ty):
    return eval_scalar_node(build_out, ty)[0]

# 1. Compare
def cmp_case(dt, op, a, b, mode=None, c=None, eps=None):
    def fn(g, _):
        n = g.nodes.new("FunctionNodeCompare")
        n.data_type = dt; n.operation = op
        if mode: n.mode = mode
        n.inputs["A"].default_value = a
        n.inputs["B"].default_value = b
        if c is not None: n.inputs["C"].default_value = c
        if eps is not None: n.inputs["Epsilon"].default_value = eps
        return n.outputs["Result"]
    return eval_one(fn, "BOOLEAN")

cmp_results = [
    cmp_case("FLOAT", "LESS_EQUAL", 1.5, 1.5),
    cmp_case("FLOAT", "EQUAL", 1.0, 1.0005, eps=0.001),
    cmp_case("INT", "NOT_EQUAL", -3, 4),
    cmp_case("VECTOR", "GREATER_THAN", v0, v1, mode="DOT_PRODUCT", c=0.2),
    cmp_case("VECTOR", "LESS_THAN", v0, v1, mode="LENGTH"),
    cmp_case("STRING", "EQUAL", "aether", "aether"),
]

# 2. BooleanMath
bool_ops = ["AND", "OR", "NOT", "NAND", "NOR", "XNOR", "XOR", "IMPLY", "NIMPLY"]
bool_results = []
for op in bool_ops:
    def fn(g, _, op=op):
        n = g.nodes.new("FunctionNodeBooleanMath"); n.operation = op
        n.inputs[0].default_value = True
        if op != "NOT": n.inputs[1].default_value = False
        return n.outputs["Boolean"]
    bool_results.append(eval_one(fn, "BOOLEAN"))

# 3. RandomValue
def rand_case(dt, lo=None, hi=None, prob=None, id_v=0, seed=0):
    def fn(g, _):
        n = g.nodes.new("FunctionNodeRandomValue"); n.data_type = dt
        id_n = g.nodes.new("FunctionNodeInputInt"); id_n.integer = id_v
        if dt == "BOOLEAN":
            n.inputs["Probability"].default_value = prob
        else:
            n.inputs[0].default_value = lo; n.inputs[1].default_value = hi
        g.links.new(id_n.outputs["Integer"], n.inputs["ID"])
        n.inputs["Seed"].default_value = seed
        return n.outputs["Value"]
    return eval_one(fn, dt)

rand_f = rand_case("FLOAT", -2.5, 7.5, id_v=13, seed=42)
rand_i = rand_case("INT", -10, 20, id_v=7, seed=99)
rand_b = rand_case("BOOLEAN", prob=0.35, id_v=5, seed=11)
rand_v = rand_case("FLOAT_VECTOR", [-1.0, 0.0, 2.0], [3.0, 5.0, 8.0], id_v=3, seed=17)

# 4. HashValue
def hash_case(dt, val, seed=7):
    def fn(g, _):
        n = g.nodes.new("FunctionNodeHashValue"); n.data_type = dt
        n.inputs["Value"].default_value = val; n.inputs["Seed"].default_value = seed
        return n.outputs["Hash"]
    return eval_one(fn, "INT")

hash_i = hash_case("INT", -12345)
hash_f = hash_case("FLOAT", 1.25)
hash_s = hash_case("STRING", "blender")
hash_v = hash_case("VECTOR", v0)

# 5. IntegerMath
int_ops = [
    ("ADD", 17, -5, 0), ("SUBTRACT", 17, -5, 0), ("MULTIPLY", 17, -5, 0), ("MULTIPLY_ADD", 3, -7, 11),
    ("DIVIDE", -17, 5, 0), ("DIVIDE_FLOOR", -17, 5, 0), ("DIVIDE_CEIL", -17, 5, 0), ("DIVIDE_ROUND", -17, 5, 0),
    ("MODULO", -17, 5, 0), ("FLOORED_MODULO", -17, 5, 0), ("POWER", -3, 5, 0), ("GCD", -24, 36, 0),
    ("LCM", 12, -18, 0), ("ABSOLUTE", -42, 0, 0), ("NEGATE", -42, 0, 0), ("SIGN", -42, 0, 0),
    ("MINIMUM", -4, 9, 0), ("MAXIMUM", -4, 9, 0),
]
int_results = []
for op, a, b, c in int_ops:
    def fn(g, _, op=op, a=a, b=b, c=c):
        n = g.nodes.new("FunctionNodeIntegerMath"); n.operation = op
        n.inputs[0].default_value = a
        if len(n.inputs) > 1: n.inputs[1].default_value = b
        if len(n.inputs) > 2: n.inputs[2].default_value = c
        return n.outputs["Value"]
    int_results.append(eval_one(fn, "INT"))

# 6. RotateEuler
def re_fn(rtype, space, rot, by=None, ax=None, ang=None):
    def fn(g, _):
        n = g.nodes.new("FunctionNodeRotateEuler"); n.rotation_type = rtype; n.space = space
        n.inputs["Rotation"].default_value = rot
        if by is not None: n.inputs["Rotate By"].default_value = by
        if ax is not None: n.inputs["Axis"].default_value = ax
        if ang is not None: n.inputs["Angle"].default_value = ang
        return n.outputs["Rotation"]
    return eval_one(fn, "FLOAT_VECTOR")
rot_e_obj = re_fn("EULER", "OBJECT", e0, by=e1)
rot_e_loc = re_fn("EULER", "LOCAL", e0, by=e1)
rot_e_aa = re_fn("AXIS_ANGLE", "OBJECT", e0, ax=axis, ang=0.9)

# 7-11. Rotation nodes
q_from_q = eval_one(lambda g, _: (lambda n: (setattr(n.inputs["W"], "default_value", quat[0]), setattr(n.inputs["X"], "default_value", quat[1]), setattr(n.inputs["Y"], "default_value", quat[2]), setattr(n.inputs["Z"], "default_value", quat[3]), n.outputs["Rotation"])[-1])(g.nodes.new("FunctionNodeQuaternionToRotation")), "QUATERNION")
q_from_e = eval_one(lambda g, _: (lambda n: (setattr(n.inputs["Euler"], "default_value", e0), n.outputs["Rotation"])[-1])(g.nodes.new("FunctionNodeEulerToRotation")), "QUATERNION")
q_from_aa = eval_one(lambda g, _: (lambda n: (setattr(n.inputs["Axis"], "default_value", axis), setattr(n.inputs["Angle"], "default_value", 1.15), n.outputs["Rotation"])[-1])(g.nodes.new("FunctionNodeAxisAngleToRotation")), "QUATERNION")
def build_rot_vec(g, _):
    aa = g.nodes.new("FunctionNodeAxisAngleToRotation")
    aa.inputs["Axis"].default_value = axis; aa.inputs["Angle"].default_value = 1.15
    rv = g.nodes.new("FunctionNodeRotateVector")
    rv.inputs["Vector"].default_value = v0
    g.links.new(aa.outputs["Rotation"], rv.inputs["Rotation"])
    return rv.outputs["Vector"]
rot_vec = eval_one(build_rot_vec, "FLOAT_VECTOR")

def build_align_q(g, _):
    er = g.nodes.new("FunctionNodeEulerToRotation"); er.inputs["Euler"].default_value = e0
    al = g.nodes.new("FunctionNodeAlignRotationToVector")
    al.axis = "Z"; al.pivot_axis = "AUTO"
    g.links.new(er.outputs["Rotation"], al.inputs["Rotation"])
    al.inputs["Vector"].default_value = v1
    al.inputs["Factor"].default_value = 0.65
    return al.outputs["Rotation"]
align_q = eval_one(build_align_q, "QUATERNION")

# 12-18. Matrix nodes
def m_op(op_name, m1, m2=None, out_name="Matrix", out_ty="FLOAT4X4"):
    def fn(g, _):
        n = g.nodes.new(op_name)
        g.links.new(make_combine_mat(g, m1), n.inputs[0])
        if m2 is not None: g.links.new(make_combine_mat(g, m2), n.inputs[1])
        return n.outputs[out_name]
    return eval_one(fn, out_ty)

m_mul = m_op("FunctionNodeMatrixMultiply", ma, mb)
m_inv = m_op("FunctionNodeInvertMatrix", ma)
m_inv_ok = m_op("FunctionNodeInvertMatrix", ma, out_name="Invertible", out_ty="BOOLEAN")
m_tp = m_op("FunctionNodeTransposeMatrix", ma)
m_det = m_op("FunctionNodeMatrixDeterminant", ma, out_name="Determinant", out_ty="FLOAT")

def mv_op(op_name, m1, vec, in_name="Vector"):
    def fn(g, _):
        n = g.nodes.new(op_name)
        n.inputs[in_name].default_value = vec
        g.links.new(make_combine_mat(g, m1), n.inputs["Transform"])
        return n.outputs[0]
    return eval_one(fn, "FLOAT_VECTOR")

tf_pt = mv_op("FunctionNodeTransformPoint", ma, v0)
tf_dir = mv_op("FunctionNodeTransformDirection", ma, v0, "Direction")
proj_pt = mv_op("FunctionNodeProjectPoint", mp, v0)

# 19-23. Geometry utility nodes
geom_verts = [[0.0, 0.0, 0.0], [2.0, 0.0, 0.0], [2.1, 3.0, 0.0], [0.0, 1.5, 0.5], [10.0, 0.0, 0.0], [10.2, 0.0, 0.0]]
geom_faces = [[0, 1, 2, 3]]
geom_vals = [1.5, -2.0, 4.25, 9.0, 3.5, -7.25]
geom_gids = [0, 0, 1, 0, 2, 0]
attrs = [("val", "FLOAT", "POINT", geom_vals), ("gid", "INT", "POINT", geom_gids)]

def build_sample(j):
    def fn(g, geo):
        nm = g.nodes.new("GeometryNodeInputNamedAttribute"); nm.data_type = "FLOAT"; nm.inputs["Name"].default_value = "val"
        si = g.nodes.new("GeometryNodeSampleIndex"); si.data_type = "FLOAT"; si.domain = "POINT"; si.clamp = True
        g.links.new(geo, si.inputs["Geometry"]); g.links.new(nm.outputs["Attribute"], si.inputs["Value"])
        si.inputs["Index"].default_value = j
        return si.outputs["Value"]
    return fn
sample_vals = [eval_scalar_node(build_sample(j), "FLOAT", verts=geom_verts, faces=geom_faces, attrs=attrs)[0] for j in [2, 0, 5, -1, 9]]

def build_fai(g, _):
    nm = g.nodes.new("GeometryNodeInputNamedAttribute"); nm.data_type = "FLOAT"; nm.inputs["Name"].default_value = "val"
    ix = g.nodes.new("GeometryNodeInputIndex")
    sub = g.nodes.new("ShaderNodeMath"); sub.operation = "SUBTRACT"
    sub.inputs[0].default_value = len(geom_verts) - 1
    g.links.new(ix.outputs["Index"], sub.inputs[1])
    ft = g.nodes.new("FunctionNodeFloatToInt"); g.links.new(sub.outputs["Value"], ft.inputs["Float"])
    fai = g.nodes.new("GeometryNodeFieldAtIndex"); fai.data_type = "FLOAT"; fai.domain = "POINT"
    g.links.new(nm.outputs["Attribute"], fai.inputs["Value"])
    g.links.new(ft.outputs[0], fai.inputs["Index"])
    return fai.outputs["Value"]
field_at = eval_scalar_node(build_fai, "FLOAT", verts=geom_verts, faces=geom_faces, attrs=attrs)

def build_ion(out_nm):
    def fn(g, _):
        gp = g.nodes.new("GeometryNodeInputNamedAttribute"); gp.data_type = "INT"; gp.inputs["Name"].default_value = "gid"
        ion = g.nodes.new("GeometryNodeIndexOfNearest")
        g.links.new(gp.outputs["Attribute"], ion.inputs["Group ID"])
        return ion.outputs[out_nm]
    return fn
ion_idx = eval_scalar_node(build_ion("Index"), "INT", verts=geom_verts, faces=geom_faces, attrs=attrs)
ion_has = eval_scalar_node(build_ion("Has Neighbor"), "BOOLEAN", verts=geom_verts, faces=geom_faces, attrs=attrs)

def eval_ds(comp, out_nm):
    def fn(g, geo):
        ds = g.nodes.new("GeometryNodeAttributeDomainSize"); ds.component = comp
        g.links.new(geo, ds.inputs["Geometry"])
        return ds.outputs[out_nm]
    return eval_scalar_node(fn, "INT", verts=geom_verts, faces=geom_faces, attrs=attrs)[0]
dom_sizes = [eval_ds("MESH", "Point Count"), eval_ds("MESH", "Edge Count"), eval_ds("MESH", "Face Count"), eval_ds("MESH", "Face Corner Count")]

def build_g2i(g, geo):
    tr = g.nodes.new("GeometryNodeTransform")
    tr.inputs["Translation"].default_value = (1.0, 0.0, 0.0)
    g.links.new(geo, tr.inputs["Geometry"])
    g2i = g.nodes.new("GeometryNodeGeometryToInstance")
    g.links.new(geo, g2i.inputs["Geometry"])
    g.links.new(tr.outputs["Geometry"], g2i.inputs["Geometry"])
    ds = g.nodes.new("GeometryNodeAttributeDomainSize"); ds.component = "INSTANCES"
    g.links.new(g2i.outputs["Instances"], ds.inputs["Geometry"])
    return ds.outputs["Instance Count"]
g2i_cnt = eval_scalar_node(build_g2i, "INT", verts=geom_verts, faces=geom_faces, attrs=attrs)[0]

inputs = {
    "mat_a": flat_m(ma), "mat_b": flat_m(mb), "mat_persp": flat_m(mp),
    "vec_0": v0, "vec_1": v1, "euler_0": e0, "euler_1": e1, "axis": axis, "quat": quat,
    "geom_verts": geom_verts, "geom_vals": geom_vals, "geom_gids": geom_gids,
}
(D / "inputs.json").write_text(json.dumps(inputs), encoding="utf-8")

out = {
    "compare": cmp_results, "boolean_math": bool_results,
    "random_float": rand_f, "random_int": rand_i, "random_bool": rand_b, "random_vec": rand_v,
    "hash_int": hash_i, "hash_float": hash_f, "hash_string": hash_s, "hash_vec": hash_v,
    "integer_math": int_results,
    "rotate_euler_obj": rot_e_obj, "rotate_euler_loc": rot_e_loc, "rotate_euler_aa": rot_e_aa,
    "quat_to_rot": q_from_q, "euler_to_rot": q_from_e, "axis_angle_to_rot": q_from_aa,
    "rotate_vector": rot_vec, "align_rot_to_vec": align_q,
    "matrix_mul": m_mul, "matrix_inv": m_inv, "matrix_inv_ok": m_inv_ok,
    "matrix_transpose": m_tp, "matrix_det": m_det,
    "transform_point": tf_pt, "transform_direction": tf_dir, "project_point": proj_pt,
    "sample_index_clamped": sample_vals, "field_at_index": field_at,
    "index_of_nearest_idx": ion_idx, "index_of_nearest_has": ion_has,
    "geometry_to_instance_count": g2i_cnt, "domain_sizes": dom_sizes,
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
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w272_func_") as td:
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
        ["cargo", "run", "--offline", "--quiet", "--target-dir", "target/sub_nodes", "-p", "aether_nodes", "--example", "w272_func"],
        input=json.dumps(inputs), capture_output=True, text=True, encoding="utf-8", cwd=ROOT, env=env,
    )
    if proc.returncode != 0:
        print("CARGO STDERR:", proc.stderr)
        raise SystemExit(proc.returncode)
    rust = json.loads(proc.stdout)

    exact = {"compare", "boolean_math", "random_int", "random_bool", "hash_int", "hash_float",
             "hash_string", "hash_vec", "integer_math", "matrix_inv_ok", "index_of_nearest_idx",
             "index_of_nearest_has", "geometry_to_instance_count", "domain_sizes"}
    cases = {}
    for k in ref:
        tol = 0 if k in exact else 1e-4
        # Compare quaternions up to sign flip (q == -q represents same 3D rotation)
        a, b = rust[k], ref[k]
        err = max_err(a, b)
        if k in ("quat_to_rot", "euler_to_rot", "axis_angle_to_rot", "align_rot_to_vec"):
            err = min(err, max_err([-x for x in a], b))
        ok = math.isfinite(err) and err <= tol
        row = {"pass": ok, "max_abs_error": err if math.isfinite(err) else None, "tolerance": tol}
        if not ok:
            row["rust"] = a
            row["blender"] = b
        cases[k] = row

    passed = sum(int(r["pass"]) for r in cases.values())
    failed = len(cases) - passed
    report = {
        "wave": "272_func",
        "blender": "5.2.2 LTS",
        "hash": EXPECTED_HASH,
        "passed": passed,
        "failed": failed,
        "nodes": [
            "FunctionNodeCompare", "FunctionNodeBooleanMath", "FunctionNodeRandomValue", "FunctionNodeHashValue",
            "FunctionNodeIntegerMath", "FunctionNodeRotateEuler", "FunctionNodeRotateVector",
            "FunctionNodeQuaternionToRotation", "FunctionNodeEulerToRotation", "FunctionNodeAxisAngleToRotation",
            "FunctionNodeAlignRotationToVector", "FunctionNodeMatrixMultiply", "FunctionNodeInvertMatrix",
            "FunctionNodeTransformPoint", "FunctionNodeTransformDirection", "FunctionNodeProjectPoint",
            "FunctionNodeTransposeMatrix", "FunctionNodeMatrixDeterminant",
            "GeometryNodeSampleIndex", "GeometryNodeFieldAtIndex", "GeometryNodeIndexOfNearest",
            "GeometryNodeGeometryToInstance", "GeometryNodeAttributeDomainSize",
        ],
        "cases": cases,
    }
    (ROOT / "mapping/w272_func_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, r in cases.items() if not r["pass"]]
    print(f"w272_func: {passed}/{len(cases)} PASS, {failed} FAIL {fails}")
    for k in fails[:10]:
        print(f"  FAIL {k}: err={cases[k]['max_abs_error']} rust={str(cases[k].get('rust'))[:140]} blender={str(cases[k].get('blender'))[:140]}")
    raise SystemExit(0 if failed == 0 else 1)

if __name__ == "__main__":
    main()
