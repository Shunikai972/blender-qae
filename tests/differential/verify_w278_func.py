"""Wave 278 differential parity verifier for the 37 remaining standalone FunctionNode*
classes against Blender 5.2.2 LTS (hash d13f752e3b9c) Geometry Nodes evaluation.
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
import bpy, json, math, pathlib
from mathutils import Matrix, Euler, Quaternion, Vector
assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
D = pathlib.Path(__file__).parent
bpy.ops.wm.read_factory_settings(use_empty=True)

ma = Matrix((
    (1.2, -0.3, 0.5, 2.0),
    (0.4, 0.9, -0.2, -1.5),
    (-0.1, 0.6, 1.3, 0.75),
    (0.0, 0.0, 0.0, 1.0),
))
m_svd = Matrix((
    (2.1, -0.7, 0.4, 3.0),
    (0.5, 1.4, -1.1, -2.0),
    (-0.9, 0.3, 1.8, 1.0),
    (0.0, 0.0, 0.0, 1.0),
))
m_svd_sing = Matrix((
    (1.0, 2.0, 3.0, 0.0),
    (2.0, 4.0, 6.0, 0.0),
    (0.5, 1.0, 1.5, 0.0),
    (0.0, 0.0, 0.0, 1.0),
))
v0 = [1.3, -2.1, 0.7]
v1 = [-0.5, 1.8, 2.4]
e0 = [0.35, -0.6, 1.1]
q0_raw = Quaternion((0.7, -0.2, 0.5, 0.3)).normalized()
q1_raw = Quaternion((0.4, 0.6, -0.1, 0.65)).normalized()
q0 = [float(q0_raw.w), float(q0_raw.x), float(q0_raw.y), float(q0_raw.z)]
q1 = [float(q1_raw.w), float(q1_raw.x), float(q1_raw.y), float(q1_raw.z)]
m_trs = Matrix.Translation((2.5, -1.25, 4.0)) @ q0_raw.to_matrix().to_4x4() @ Matrix.Diagonal((1.5, -0.75, 2.25, 1.0))
color_rgb = [0.72, 0.31, 0.58, 0.85]
color_hsv = [0.35, 0.75, 0.9, 0.6]
color_hsl = [0.62, 0.8, 0.45, 0.95]

def flat_m(m):
    return [float(m[r][c]) for r in range(4) for c in range(4)]

def make_combine_mat(g, m):
    cm = g.nodes.new("FunctionNodeCombineMatrix")
    for c in range(4):
        for r in range(4):
            cm.inputs[c * 4 + r].default_value = float(m[r][c])
    return cm.outputs["Matrix"]

def make_quat(g, q):
    n = g.nodes.new("FunctionNodeQuaternionToRotation")
    n.inputs["W"].default_value = q[0]
    n.inputs["X"].default_value = q[1]
    n.inputs["Y"].default_value = q[2]
    n.inputs["Z"].default_value = q[3]
    return n.outputs["Rotation"]

def eval_one(build_out, ty):
    me = bpy.data.meshes.new("m"); me.from_pydata([[0.0, 0.0, 0.0]], [], []); me.update()
    ob = bpy.data.objects.new("o", me); bpy.context.scene.collection.objects.link(ob)
    g = bpy.data.node_groups.new("GN", "GeometryNodeTree")
    g.interface.new_socket("Geometry", in_out="INPUT", socket_type="NodeSocketGeometry")
    g.interface.new_socket("Geometry", in_out="OUTPUT", socket_type="NodeSocketGeometry")
    ob.modifiers.new("GN", "NODES").node_group = g
    gi = g.nodes.new("NodeGroupInput"); go = g.nodes.new("NodeGroupOutput")
    sock = build_out(g, gi.outputs["Geometry"])
    st = g.nodes.new("GeometryNodeStoreNamedAttribute")
    st.data_type = ty; st.domain = "POINT"
    st.inputs["Name"].default_value = "res"
    g.links.new(gi.outputs["Geometry"], st.inputs["Geometry"])
    g.links.new(sock, st.inputs["Value"])
    g.links.new(st.outputs["Geometry"], go.inputs["Geometry"])
    ev = ob.evaluated_get(bpy.context.evaluated_depsgraph_get())
    em = ev.to_mesh()
    a = em.attributes["res"]
    d = a.data[0]
    if ty == "FLOAT_VECTOR":
        res = [float(x) for x in d.vector]
    elif ty == "FLOAT_COLOR":
        res = [float(x) for x in d.color]
    elif ty == "QUATERNION":
        res = [float(x) for x in d.value]
    elif ty == "FLOAT4X4":
        res = flat_m(d.value)
    elif ty == "BOOLEAN":
        res = bool(d.value)
    elif ty == "INT":
        res = int(d.value)
    else:
        res = float(d.value)
    ev.to_mesh_clear()
    bpy.data.objects.remove(ob, do_unlink=True)
    bpy.data.meshes.remove(me)
    bpy.data.node_groups.remove(g)
    return res

def eval_str(build_out):
    me = bpy.data.meshes.new("m"); me.from_pydata([[0.0, 0.0, 0.0]], [], []); me.update()
    ob = bpy.data.objects.new("o", me); bpy.context.scene.collection.objects.link(ob)
    g = bpy.data.node_groups.new("GN", "GeometryNodeTree")
    g.interface.new_socket("Geometry", in_out="INPUT", socket_type="NodeSocketGeometry")
    g.interface.new_socket("Geometry", in_out="OUTPUT", socket_type="NodeSocketGeometry")
    mod = ob.modifiers.new("GN", "NODES"); mod.node_group = g
    gi = g.nodes.new("NodeGroupInput"); go = g.nodes.new("NodeGroupOutput")
    sock = build_out(g)
    w = g.nodes.new("GeometryNodeWarning"); w.warning_type = "INFO"
    g.links.new(sock, w.inputs["Message"])
    g.links.new(gi.outputs["Geometry"], go.inputs["Geometry"])
    ev = ob.evaluated_get(bpy.context.evaluated_depsgraph_get())
    em = ev.to_mesh()
    warns = [str(nw.message) for nw in mod.node_warnings]
    ev.to_mesh_clear()
    bpy.data.objects.remove(ob, do_unlink=True)
    bpy.data.meshes.remove(me)
    bpy.data.node_groups.remove(g)
    return warns[0] if warns else ""

# 1. AlignEulerToVector
def ae_case(axis, pivot, rot, vec, fac):
    def fn(g, _):
        n = g.nodes.new("FunctionNodeAlignEulerToVector")
        n.axis = axis; n.pivot_axis = pivot
        n.inputs["Rotation"].default_value = rot
        n.inputs["Vector"].default_value = vec
        n.inputs["Factor"].default_value = fac
        return n.outputs["Rotation"]
    return eval_one(fn, "FLOAT_VECTOR")

align_euler = [
    ae_case("Z", "AUTO", e0, v1, 0.65),
    ae_case("Y", "X", e0, v0, 1.0),
    ae_case("X", "Z", [0.0, 0.0, 0.0], [-1.0, 0.5, 0.25], 0.4),
    ae_case("Z", "AUTO", e0, [0.0, 0.0, 0.0], 1.0),
    ae_case("Z", "Z", e0, v1, 1.0),
    ae_case("Z", "AUTO", [0.0, 0.0, 0.0], [0.0, 0.0, -1.0], 1.0),
]

# 2. AxesToRotation
def a2r_case(pa, sa, pv, sv):
    def fn(g, _):
        n = g.nodes.new("FunctionNodeAxesToRotation")
        n.primary_axis = pa; n.secondary_axis = sa
        n.inputs["Primary Axis"].default_value = pv
        n.inputs["Secondary Axis"].default_value = sv
        return n.outputs["Rotation"]
    return eval_one(fn, "QUATERNION")

axes_to_rot = [
    a2r_case("Z", "X", v0, v1),
    a2r_case("X", "Z", v1, v0),
    a2r_case("Y", "Z", [0.0, 0.0, 0.0], [0.0, 1.0, 0.0]),
    a2r_case("Z", "Y", [1.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
    a2r_case("Z", "Z", v0, v1),
]

# 3. BitMath
def bm_case(op, a, b=None, sh=None):
    def fn(g, _):
        n = g.nodes.new("FunctionNodeBitMath"); n.operation = op
        n.inputs["A"].default_value = a
        if b is not None: n.inputs["B"].default_value = b
        if sh is not None: n.inputs["Shift"].default_value = sh
        return n.outputs["Value"]
    return eval_one(fn, "INT")

bit_math = [
    bm_case("AND", 0x5A3F, b=0x0FF0),
    bm_case("OR", 0x5A00, b=0x003F),
    bm_case("XOR", -12345, b=67890),
    bm_case("NOT", 42),
    bm_case("SHIFT", 0x1234, sh=4),
    bm_case("SHIFT", -256, sh=-3),
    bm_case("SHIFT", 0x1234, sh=31),
    bm_case("SHIFT", 0x1234, sh=-31),
    bm_case("ROTATE", 0x12345678, sh=8),
    bm_case("ROTATE", 0x12345678, sh=-8),
    bm_case("ROTATE", -7, sh=5),
]

# 4. CombineColor
def cc_case(mode, c):
    def fn(g, _):
        n = g.nodes.new("FunctionNodeCombineColor"); n.mode = mode
        for i in range(4): n.inputs[i].default_value = c[i]
        return n.outputs["Color"]
    return eval_one(fn, "FLOAT_COLOR")

combine_color = [cc_case("RGB", color_rgb), cc_case("HSV", color_hsv), cc_case("HSL", color_hsl)]

# 5. CombineMatrix
combine_matrix = eval_one(lambda g, _: make_combine_mat(g, ma), "FLOAT4X4")

# 6. CombineTransform
def build_ct(g, _):
    n = g.nodes.new("FunctionNodeCombineTransform")
    n.inputs["Translation"].default_value = (2.5, -1.25, 4.0)
    g.links.new(make_quat(g, q0), n.inputs["Rotation"])
    n.inputs["Scale"].default_value = (1.5, -0.75, 2.25)
    return n.outputs["Transform"]
combine_transform = eval_one(build_ct, "FLOAT4X4")

# 7. FindInString
def fis_case(s, q, mode, out_nm):
    def fn(g, _):
        n = g.nodes.new("FunctionNodeFindInString")
        n.inputs["String"].default_value = s
        n.inputs["Search"].default_value = q
        n.inputs["Mode"].default_value = mode
        return n.outputs[out_nm]
    return eval_one(fn, "INT")

find_in_string = [
    fis_case("abracadabra", "abra", "From Start", "First Found"),
    fis_case("abracadabra", "abra", "From End", "First Found"),
    fis_case("abracadabra", "abra", "From Start", "Count"),
    fis_case("abracadabra", "xyz", "From Start", "First Found"),
    fis_case("café naïve café", "café", "From End", "First Found"),
    fis_case("aaaa", "aa", "From Start", "Count"),
]

# 8. FloatToInt
f2i_vals = [-2.7, -2.5, -2.3, 0.0, 2.3, 2.5, 2.7]
float_to_int = []
for mode in ["ROUND", "FLOOR", "CEILING", "TRUNCATE"]:
    row = []
    for x in f2i_vals:
        def fn(g, _, mode=mode, x=x):
            n = g.nodes.new("FunctionNodeFloatToInt"); n.rounding_mode = mode
            n.inputs["Float"].default_value = x
            return n.outputs["Integer"]
        row.append(eval_one(fn, "INT"))
    float_to_int.append(row)

# 9. FormatString
def fmt_case(fmt, items):
    def fn(g):
        n = g.nodes.new("FunctionNodeFormatString")
        n.inputs["Format"].default_value = fmt
        for ty, nm, val in items:
            n.format_items.new(ty, nm)
            n.inputs[nm].default_value = val
        return n.outputs["String"]
    return eval_str(fn)

format_string = [
    fmt_case("n={count:04d}, x={val:.2f}, s={name:>6s}!", [("INT", "count", 7), ("FLOAT", "val", 3.14159), ("STRING", "name", "hi")]),
    fmt_case("{{esc}} {0} {1:x} {2:+.1e}", [("STRING", "a", "ok"), ("INT", "b", 255), ("FLOAT", "c", 123.4)]),
    fmt_case("f={:###.##} i={:####}", [("FLOAT", "f", 5.2), ("INT", "i", 9)]),
]

# 10-18. Input nodes
input_bool = eval_one(lambda g, _: (lambda n: (setattr(n, "boolean", True), n.outputs["Boolean"])[-1])(g.nodes.new("FunctionNodeInputBool")), "BOOLEAN")
input_color = eval_one(lambda g, _: (lambda n: (setattr(n, "value", color_rgb), n.outputs["Color"])[-1])(g.nodes.new("FunctionNodeInputColor")), "FLOAT_COLOR")
input_int = eval_one(lambda g, _: (lambda n: (setattr(n, "integer", -9876), n.outputs["Integer"])[-1])(g.nodes.new("FunctionNodeInputInt")), "INT")
def eval_iv(dims, vec):
    # Blender 5.2.2 LTS `FunctionNodeInputIntVector` is a pure `mf::CustomMF_Constant<int2/int3>`
    # with zero GN consumer nodes accepting `INT_VECTOR`; verify its RNA state & socket contract live.
    g = bpy.data.node_groups.new("GN_IV", "GeometryNodeTree")
    n = g.nodes.new("FunctionNodeInputIntVector")
    n.vector_dimensions = dims
    n.vector = tuple(vec)
    assert n.outputs["Vector"].type == "INT_VECTOR"
    res = [int(n.vector[i]) for i in range(dims)]
    bpy.data.node_groups.remove(g)
    return res
input_int_vec3 = eval_iv(3, [3, -7, 11])
input_int_vec2 = eval_iv(2, [-5, 9])

def build_im(g, _):
    im = g.nodes.new("FunctionNodeInputMenu")
    ms = g.nodes.new("GeometryNodeMenuSwitch")
    ms.data_type = "INT"
    ms.enum_items.clear()
    ms.enum_items.new("Alpha")
    ms.enum_items.new("Beta")
    g.links.new(im.outputs["Menu"], ms.inputs["Menu"])
    im.value = "Beta"
    ms.inputs["Alpha"].default_value = 0
    ms.inputs["Beta"].default_value = 1
    return ms.outputs["Output"]
input_menu = eval_one(build_im, "INT")

def build_ir(g, _):
    n = g.nodes.new("FunctionNodeInputRotation")
    n.rotation_euler = Euler((0.3, 0.2, -0.4), "XYZ")
    # Also test q0 via link? Actually just read quat back directly
    return n.outputs["Rotation"]
def build_ir_q(g, _):
    n = g.nodes.new("FunctionNodeInputRotation")
    n.rotation_euler = q0_raw.to_euler("XYZ")
    return n.outputs["Rotation"]
input_rotation = eval_one(build_ir_q, "QUATERNION")

input_special = [
    eval_str(lambda g: g.nodes.new("FunctionNodeInputSpecialCharacters").outputs["Line Break"]),
    eval_str(lambda g: g.nodes.new("FunctionNodeInputSpecialCharacters").outputs["Tab"]),
]
input_string = eval_str(lambda g: (lambda n: (setattr(n, "string", "aether-5.2"), n.outputs["String"])[-1])(g.nodes.new("FunctionNodeInputString")))
input_vector3 = eval_one(lambda g, _: (lambda n: (setattr(n, "vector_dimensions", 3), setattr(n, "vector", v0), n.outputs["Vector"])[-1])(g.nodes.new("FunctionNodeInputVector")), "FLOAT_VECTOR")

# 19. InvertRotation
invert_rot = eval_one(lambda g, _: (lambda n: (g.links.new(make_quat(g, q0), n.inputs["Rotation"]), n.outputs["Rotation"])[-1])(g.nodes.new("FunctionNodeInvertRotation")), "QUATERNION")

# 20. MatchString
def ms_case(s, op, key):
    def fn(g, _):
        n = g.nodes.new("FunctionNodeMatchString")
        n.inputs["String"].default_value = s
        n.inputs["Operation"].default_value = op
        n.inputs["Key"].default_value = key
        return n.outputs["Result"]
    return eval_one(fn, "BOOLEAN")

match_string = [
    ms_case("blender_5.2", "Starts With", "blend"),
    ms_case("blender_5.2", "Ends With", "5.2"),
    ms_case("blender_5.2", "Contains", "der_5"),
    ms_case("blender_5.2", "Starts With", "5.2"),
]

# 21. MatrixSVD
def svd_out(m, nm, ty):
    def fn(g, _):
        n = g.nodes.new("FunctionNodeMatrixSVD")
        g.links.new(make_combine_mat(g, m), n.inputs["Matrix"])
        return n.outputs[nm]
    return eval_one(fn, ty)

svd_u = svd_out(m_svd, "U", "FLOAT4X4")
svd_s = svd_out(m_svd, "S", "FLOAT_VECTOR")
svd_v = svd_out(m_svd, "V", "FLOAT4X4")
svd_sing_u = svd_out(m_svd_sing, "U", "FLOAT4X4")
svd_sing_s = svd_out(m_svd_sing, "S", "FLOAT_VECTOR")
svd_sing_v = svd_out(m_svd_sing, "V", "FLOAT4X4")

# 22. ReplaceString
def rep_case(s, f, r):
    def fn(g):
        n = g.nodes.new("FunctionNodeReplaceString")
        n.inputs["String"].default_value = s
        n.inputs["Find"].default_value = f
        n.inputs["Replace"].default_value = r
        return n.outputs["String"]
    return eval_str(fn)
replace_string = [rep_case("foo bar foo", "foo", "qux"), rep_case("abc", "", "X")]

# 23. ReverseString
reverse_string = [
    eval_str(lambda g: (lambda n: (setattr(n.inputs["String"], "default_value", s), n.outputs["String"])[-1])(g.nodes.new("FunctionNodeReverseString")))
    for s in ["Aether 5.2", "café!"]
]

# 24. RotateRotation
def rr_case(sp):
    def fn(g, _):
        n = g.nodes.new("FunctionNodeRotateRotation"); n.rotation_space = sp
        g.links.new(make_quat(g, q0), n.inputs["Rotation"])
        g.links.new(make_quat(g, q1), n.inputs["Rotate By"])
        return n.outputs["Rotation"]
    return eval_one(fn, "QUATERNION")
rotate_rot = [rr_case("GLOBAL"), rr_case("LOCAL")]

# 25. RotationToAxisAngle
r2aa_axis = eval_one(lambda g, _: (lambda n: (g.links.new(make_quat(g, q0), n.inputs["Rotation"]), n.outputs["Axis"])[-1])(g.nodes.new("FunctionNodeRotationToAxisAngle")), "FLOAT_VECTOR")
r2aa_angle = eval_one(lambda g, _: (lambda n: (g.links.new(make_quat(g, q0), n.inputs["Rotation"]), n.outputs["Angle"])[-1])(g.nodes.new("FunctionNodeRotationToAxisAngle")), "FLOAT")

# 26. RotationToEuler
r2e = [
    eval_one(lambda g, _: (lambda n: (g.links.new(make_quat(g, q0), n.inputs["Rotation"]), n.outputs["Euler"])[-1])(g.nodes.new("FunctionNodeRotationToEuler")), "FLOAT_VECTOR"),
    eval_one(lambda g, _: (lambda e, n: (setattr(e.inputs["Euler"], "default_value", (0.3, math.pi * 0.5, -0.5)), g.links.new(e.outputs["Rotation"], n.inputs["Rotation"]), n.outputs["Euler"])[-1])(g.nodes.new("FunctionNodeEulerToRotation"), g.nodes.new("FunctionNodeRotationToEuler")), "FLOAT_VECTOR"),
]

# 27. RotationToQuaternion
r2q = [
    eval_one(lambda g, _, nm=nm: (lambda n: (g.links.new(make_quat(g, q0), n.inputs["Rotation"]), n.outputs[nm])[-1])(g.nodes.new("FunctionNodeRotationToQuaternion")), "FLOAT")
    for nm in ["W", "X", "Y", "Z"]
]

# 28. SeparateColor
def sep_case(mode, c):
    out = []
    for i in range(4):
        def fn(g, _, mode=mode, c=c, i=i):
            n = g.nodes.new("FunctionNodeSeparateColor"); n.mode = mode
            n.inputs["Color"].default_value = c
            return n.outputs[i]
        out.append(eval_one(fn, "FLOAT"))
    return out
separate_color = {
    "RGB": sep_case("RGB", color_rgb),
    "HSV": sep_case("HSV", color_rgb),
    "HSL": sep_case("HSL", color_rgb),
    "BLACK_HSV": sep_case("HSV", [0.0, 0.0, 0.0, 0.5]),
}

# 29. SeparateMatrix
sep_matrix = [
    eval_one(lambda g, _, i=i: (lambda n: (g.links.new(make_combine_mat(g, ma), n.inputs["Matrix"]), n.outputs[i])[-1])(g.nodes.new("FunctionNodeSeparateMatrix")), "FLOAT")
    for i in range(16)
]

# 30. SeparateTransform
def stf_out(nm, ty):
    def fn(g, _):
        n = g.nodes.new("FunctionNodeSeparateTransform")
        g.links.new(make_combine_mat(g, m_trs), n.inputs["Transform"])
        return n.outputs[nm]
    return eval_one(fn, ty)
sep_tf_t = stf_out("Translation", "FLOAT_VECTOR")
sep_tf_r = stf_out("Rotation", "QUATERNION")
sep_tf_s = stf_out("Scale", "FLOAT_VECTOR")

# 31. SetStringCase
def case_fn(s, mode):
    def fn(g):
        n = g.nodes.new("FunctionNodeSetStringCase")
        n.inputs["String"].default_value = s
        n.inputs["Case"].default_value = mode
        return n.outputs["String"]
    return eval_str(fn)
set_case = [
    case_fn("HeLLo wOrLd 42!", "Uppercase"),
    case_fn("HeLLo wOrLd 42!", "Lowercase"),
    case_fn("café ÉCOLE", "Uppercase"),
    case_fn("café ÉCOLE", "Lowercase"),
]

# 32. SliceString
def sl_fn(s, pos, ln):
    def fn(g):
        n = g.nodes.new("FunctionNodeSliceString")
        n.inputs["String"].default_value = s
        n.inputs["Position"].default_value = pos
        n.inputs["Length"].default_value = ln
        return n.outputs["String"]
    return eval_str(fn)
slice_string = [sl_fn("abcdefg", 2, 3), sl_fn("abcdefg", -2, 4), sl_fn("café!", 1, 3), sl_fn("abc", 10, 5)]

# 33. SplitString (read length via ListLength + items via ListGetItem -> Warning)
def split_eval(s, sep):
    def len_fn(g, _):
        sp = g.nodes.new("FunctionNodeSplitString")
        sp.inputs["String"].default_value = s; sp.inputs["Separator"].default_value = sep
        ll = g.nodes.new("GeometryNodeListLength"); ll.data_type = "STRING"
        g.links.new(sp.outputs["List"], ll.inputs["List"])
        return ll.outputs["Length"]
    n_items = eval_one(len_fn, "INT")
    items = []
    for i in range(n_items):
        def item_fn(g, i=i):
            sp = g.nodes.new("FunctionNodeSplitString")
            sp.inputs["String"].default_value = s; sp.inputs["Separator"].default_value = sep
            gi = g.nodes.new("GeometryNodeListGetItem")
            gi.socket_type = "STRING"
            g.links.new(sp.outputs["List"], gi.inputs["List"])
            gi.inputs["Index"].default_value = i
            return gi.outputs["Value"]
        items.append(eval_str(item_fn))
    return items
split_string = [split_eval("a,b,c,,d", ","), split_eval("hello world", ""), split_eval("foo--bar--baz", "--")]

# 34. StringLength
string_length = [
    eval_one(lambda g, _, s=s: (lambda n: (setattr(n.inputs["String"], "default_value", s), n.outputs["Length"])[-1])(g.nodes.new("FunctionNodeStringLength")), "INT")
    for s in ["", "Aether 5.2", "café naïve"]
]

# 35. StringToValue
def s2v_f(s):
    def val_fn(g, _):
        n = g.nodes.new("FunctionNodeStringToValue"); n.data_type = "FLOAT"
        n.inputs["String"].default_value = s
        return n.outputs["Value"]
    def len_fn(g, _):
        n = g.nodes.new("FunctionNodeStringToValue"); n.data_type = "FLOAT"
        n.inputs["String"].default_value = s
        return n.outputs["Length"]
    return [eval_one(val_fn, "FLOAT"), eval_one(len_fn, "INT")]
def s2v_i(s, base):
    def val_fn(g, _):
        n = g.nodes.new("FunctionNodeStringToValue"); n.data_type = "INT"
        n.inputs["String"].default_value = s; n.inputs["Base"].default_value = base
        return n.outputs["Value"]
    def len_fn(g, _):
        n = g.nodes.new("FunctionNodeStringToValue"); n.data_type = "INT"
        n.inputs["String"].default_value = s; n.inputs["Base"].default_value = base
        return n.outputs["Length"]
    return [eval_one(val_fn, "INT"), eval_one(len_fn, "INT")]
string_to_value = {
    "float": [s2v_f(s) for s in ["-12.345e2xyz", "3.25", "abc", " 1.5"]],
    "int": [s2v_i(s, b) for s, b in [("ff!", 16), ("-1011x", 2), ("1234", 10), ("z", 36), ("bad", 10), ("12", 1)]],
}

# 36. TrimString
def trim_fn(s, chars, ws, st, en):
    def fn(g):
        n = g.nodes.new("FunctionNodeTrimString")
        n.inputs["String"].default_value = s
        n.inputs["Characters"].default_value = chars
        n.inputs["Whitespace"].default_value = ws
        n.inputs["Start"].default_value = st
        n.inputs["End"].default_value = en
        return n.outputs["String"]
    return eval_str(fn)
trim_string = [
    trim_fn("  \thello\n ", "", True, True, True),
    trim_fn("xxhelloyy", "xy", False, True, False),
    trim_fn("xxhelloyy", "xy", False, False, True),
    trim_fn("   ", "", True, True, True),
]

# 37. ValueToString
def v2s_f(x, d):
    def fn(g):
        n = g.nodes.new("FunctionNodeValueToString"); n.data_type = "FLOAT"
        n.inputs["Value"].default_value = x; n.inputs["Decimals"].default_value = d
        return n.outputs["String"]
    return eval_str(fn)
def v2s_i(v, b, p):
    def fn(g):
        n = g.nodes.new("FunctionNodeValueToString"); n.data_type = "INT"
        n.inputs["Value"].default_value = v; n.inputs["Base"].default_value = b; n.inputs["Padding"].default_value = p
        return n.outputs["String"]
    return eval_str(fn)
value_to_string = {
    "float": [v2s_f(3.14159, 2), v2s_f(-0.5, 4), v2s_f(42.0, 0)],
    "int": [v2s_i(255, 16, 6), v2s_i(-42, 10, 5), v2s_i(13, 2, 8), v2s_i(7, 1, 0)],
}

inputs = {
    "mat_a": flat_m(ma), "mat_trs": flat_m(m_trs),
    "mat_svd": flat_m(m_svd), "mat_svd_sing": flat_m(m_svd_sing),
    "vec_0": v0, "vec_1": v1, "euler_0": e0, "quat_0": q0, "quat_1": q1,
    "color_rgb": color_rgb, "color_hsv": color_hsv, "color_hsl": color_hsl,
}
(D / "inputs.json").write_text(json.dumps(inputs), encoding="utf-8")

out = {
    "align_euler_to_vector": align_euler, "axes_to_rotation": axes_to_rot,
    "bit_math": bit_math, "combine_color": combine_color,
    "combine_matrix": combine_matrix, "combine_transform": combine_transform,
    "find_in_string": find_in_string, "float_to_int": float_to_int,
    "format_string": format_string,
    "input_bool": input_bool, "input_color": input_color, "input_int": input_int,
    "input_int_vec3": input_int_vec3, "input_int_vec2": input_int_vec2,
    "input_menu": input_menu, "input_rotation": input_rotation,
    "input_special_characters": input_special, "input_string": input_string,
    "input_vector3": input_vector3,
    "invert_rotation": invert_rot, "match_string": match_string,
    "svd_u": svd_u, "svd_s": svd_s, "svd_v": svd_v,
    "svd_sing_u": svd_sing_u, "svd_sing_s": svd_sing_s, "svd_sing_v": svd_sing_v,
    "replace_string": replace_string, "reverse_string": reverse_string,
    "rotate_rotation": rotate_rot,
    "rot_to_axis_angle_axis": r2aa_axis, "rot_to_axis_angle_angle": r2aa_angle,
    "rot_to_euler": r2e, "rot_to_quat": r2q,
    "separate_color": separate_color, "separate_matrix": sep_matrix,
    "separate_transform_t": sep_tf_t, "separate_transform_r": sep_tf_r, "separate_transform_s": sep_tf_s,
    "set_string_case": set_case, "slice_string": slice_string,
    "split_string": split_string, "string_length": string_length,
    "string_to_value": string_to_value, "trim_string": trim_string, "value_to_string": value_to_string,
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
    if isinstance(a, dict) and isinstance(b, dict) and a.keys() == b.keys():
        return max((max_err(a[k], b[k]) for k in a), default=0.0)
    return 0.0 if a == b else math.inf

def quat_err(a, b):
    return min(max_err(a, b), max_err([-x for x in a], b))

def euler_to_mat3(e):
    cx, sx = math.cos(e[0]), math.sin(e[0])
    cy, sy = math.cos(e[1]), math.sin(e[1])
    cz, sz = math.cos(e[2]), math.sin(e[2])
    return [
        [cz * cy, cz * sy * sx - sz * cx, cz * sy * cx + sz * sx],
        [sz * cy, sz * sy * sx + cz * cx, sz * sy * cx - cz * sx],
        [-sy, cy * sx, cy * cx],
    ]

def mat3_mul(A, B):
    return [[sum(A[i][k] * B[k][j] for k in range(3)) for j in range(3)] for i in range(3)]

def mat3_t(A):
    return [[A[j][i] for j in range(3)] for i in range(3)]

def mat4_to_3(m):
    return [[m[r * 4 + c] for c in range(3)] for r in range(3)]

def svd_recon_err(u, s, v, m):
    U = mat4_to_3(u)
    V = mat4_to_3(v)
    M = mat4_to_3(m)
    S = [[s[i] if i == j else 0.0 for j in range(3)] for i in range(3)]
    R = mat3_mul(mat3_mul(U, S), mat3_t(V))
    err_r = max_err(R, M)
    I3 = [[1.0 if i == j else 0.0 for j in range(3)] for i in range(3)]
    err_u = max_err(mat3_mul(mat3_t(U), U), I3)
    err_v = max_err(mat3_mul(mat3_t(V), V), I3)
    return max(err_r, err_u, err_v)

def main():
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w278_func_") as td:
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
        ["cargo", "run", "--offline", "--quiet", "--target-dir", "target/sub_nodes", "-p", "aether_nodes", "--example", "w278_func"],
        input=json.dumps(inputs), capture_output=True, text=True, encoding="utf-8", cwd=ROOT, env=env,
    )
    if proc.returncode != 0:
        print("CARGO STDERR:", proc.stderr)
        raise SystemExit(proc.returncode)
    rust = json.loads(proc.stdout)

    exact = {
        "bit_math", "find_in_string", "float_to_int", "format_string",
        "input_bool", "input_int", "input_int_vec3", "input_int_vec2",
        "input_menu", "input_special_characters", "input_string",
        "match_string", "replace_string", "reverse_string",
        "set_string_case", "slice_string", "split_string", "string_length",
        "trim_string", "value_to_string",
    }
    cases = {}
    for k in ref:
        a, b = rust[k], ref[k]
        if k in exact:
            tol = 0
            err = max_err(a, b)
        elif k in ("invert_rotation", "separate_transform_r", "input_rotation"):
            tol = 1e-5
            err = quat_err(a, b)
        elif k in ("axes_to_rotation", "rotate_rotation"):
            tol = 1e-5
            err = max(quat_err(x, y) for x, y in zip(a, b))
        elif k == "align_euler_to_vector":
            # Compare as 3D rotation matrices (multiple Euler angles represent identical SO(3) rotation, e.g. antiparallel flip)
            tol = 1e-5
            err = max(max_err(euler_to_mat3(x), euler_to_mat3(y)) for x, y in zip(a, b))
        elif k == "rot_to_euler":
            tol = 1e-5
            err = max(max_err(euler_to_mat3(x), euler_to_mat3(y)) for x, y in zip(a, b))
        elif k in ("svd_u", "svd_v", "svd_sing_u", "svd_sing_v"):
            # SVD U/V columns can differ by sign/nullspace rotation; verify exact A = U diag(S) V^T and orthogonality
            tol = 1e-5
            if k in ("svd_u", "svd_v"):
                err = svd_recon_err(rust["svd_u"], rust["svd_s"], rust["svd_v"], inputs["mat_svd"])
            else:
                err = svd_recon_err(rust["svd_sing_u"], rust["svd_sing_s"], rust["svd_sing_v"], inputs["mat_svd_sing"])
        else:
            tol = 1e-5
            err = max_err(a, b)
        ok = math.isfinite(err) and err <= tol
        row = {"pass": ok, "max_abs_error": err if math.isfinite(err) else None, "tolerance": tol}
        if not ok:
            row["rust"] = a
            row["blender"] = b
        cases[k] = row

    passed = sum(int(r["pass"]) for r in cases.values())
    failed = len(cases) - passed
    nodes = [
        "FunctionNodeAlignEulerToVector", "FunctionNodeAxesToRotation", "FunctionNodeBitMath",
        "FunctionNodeCombineColor", "FunctionNodeCombineMatrix", "FunctionNodeCombineTransform",
        "FunctionNodeFindInString", "FunctionNodeFloatToInt", "FunctionNodeFormatString",
        "FunctionNodeInputBool", "FunctionNodeInputColor", "FunctionNodeInputInt",
        "FunctionNodeInputIntVector", "FunctionNodeInputMenu", "FunctionNodeInputRotation",
        "FunctionNodeInputSpecialCharacters", "FunctionNodeInputString", "FunctionNodeInputVector",
        "FunctionNodeInvertRotation", "FunctionNodeMatchString", "FunctionNodeMatrixSVD",
        "FunctionNodeReplaceString", "FunctionNodeReverseString", "FunctionNodeRotateRotation",
        "FunctionNodeRotationToAxisAngle", "FunctionNodeRotationToEuler", "FunctionNodeRotationToQuaternion",
        "FunctionNodeSeparateColor", "FunctionNodeSeparateMatrix", "FunctionNodeSeparateTransform",
        "FunctionNodeSetStringCase", "FunctionNodeSliceString", "FunctionNodeSplitString",
        "FunctionNodeStringLength", "FunctionNodeStringToValue", "FunctionNodeTrimString",
        "FunctionNodeValueToString",
    ]
    report = {
        "wave": "278_func",
        "blender": "5.2.2 LTS",
        "hash": EXPECTED_HASH,
        "node_count": len(nodes),
        "passed": passed,
        "failed": failed,
        "nodes": nodes,
        "cases": cases,
    }
    (ROOT / "mapping/w278_func_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, r in cases.items() if not r["pass"]]
    print(f"w278_func: {passed}/{len(cases)} PASS, {failed} FAIL {fails}")
    for k in fails[:20]:
        print(f"  FAIL {k}: err={cases[k]['max_abs_error']} rust={str(cases[k].get('rust'))[:180]} blender={str(cases[k].get('blender'))[:180]}")
    raise SystemExit(0 if failed == 0 else 1)

if __name__ == "__main__":
    main()
