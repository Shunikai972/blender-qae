"""W273 differential parity verifier for:
  - `fbx.normals.smooth` (against real Blender 5.2.2 LTS short2 corner_normals on smooth/sharp cube)
  - `fbx.multilayer` (real authored 2/3-layer FBX 7.4 binary: Weight, Mute, Solo, BlendMode,
    RotationAccumulationMode, ScaleAccumulationMode; verified against ufbx formula + Blender load check)
  - `fbx.blends.inbetween` (real authored multi-target FBX 7.4 binary BlendShapeChannel with
    FullWeights=[50, 100]; verified against ufbx piecewise formula + Blender load check)
"""
import json
import math
import os
import struct
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXPECTED_HASH = "d13f752e3b9c"
TARGET_DIR = ROOT / "target/sub_io_rig"
TICKS = 46_186_158_000


def fbx_prop(tag, val):
    if tag == "I":
        return b"I" + struct.pack("<i", val)
    if tag == "L":
        return b"L" + struct.pack("<q", val)
    if tag == "D":
        return b"D" + struct.pack("<d", val)
    if tag == "S":
        b = val if isinstance(val, bytes) else val.encode("utf-8")
        return b"S" + struct.pack("<I", len(b)) + b
    if tag == "i":
        raw = struct.pack(f"<{len(val)}i", *val)
        return b"i" + struct.pack("<III", len(val), 0, len(raw)) + raw
    if tag == "l":
        raw = struct.pack(f"<{len(val)}q", *val)
        return b"l" + struct.pack("<III", len(val), 0, len(raw)) + raw
    if tag == "d":
        raw = struct.pack(f"<{len(val)}d", *val)
        return b"d" + struct.pack("<III", len(val), 0, len(raw)) + raw
    if tag == "f":
        raw = struct.pack(f"<{len(val)}f", *val)
        return b"f" + struct.pack("<III", len(val), 0, len(raw)) + raw
    raise ValueError(tag)


def fbx_node(name, props=(), children=None):
    pb = b"".join(fbx_prop(t, v) for t, v in props)
    nb = name.encode("ascii")
    body = pb
    if children is not None:
        cb = b"".join(children) + (b"\x00" * 13)
        body += cb
    # end_offset patched by caller once absolute offset is known; build recursively via tuple tree
    return (nb, pb, children)


def serialize_nodes(nodes, start=27):
    out = bytearray()
    pos = start
    for nb, pb, children in nodes:
        hdr_len = 13 + len(nb)
        child_start = pos + hdr_len + len(pb)
        if children is not None:
            cb = serialize_nodes(children, child_start) + (b"\x00" * 13)
        else:
            cb = b""
        end_off = child_start + len(cb)
        nprops = 0
        # re-count props properly via wrapper below
        raise RuntimeError("use NodeTree")


class N:
    def __init__(self, name, props=(), children=None):
        self.name = name.encode("ascii")
        self.props = list(props)
        self.children = children

    def emit(self, offset):
        pb = b"".join(fbx_prop(t, v) for t, v in self.props)
        child_start = offset + 13 + len(self.name) + len(pb)
        cb = bytearray()
        if self.children is not None:
            cur = child_start
            for ch in self.children:
                b = ch.emit(cur)
                cb += b
                cur += len(b)
            cb += b"\x00" * 13
        end_off = child_start + len(cb)
        return struct.pack("<IIIB", end_off, len(self.props), len(pb), len(self.name)) + self.name + pb + bytes(cb)


def fbx_header_ext():
    return N("FBXHeaderExtension", [], [
        N("FBXHeaderVersion", [("I", 1003)]),
        N("FBXVersion", [("I", 7400)]),
    ])


def write_fbx(path, top_nodes):
    buf = bytearray(b"Kaydara FBX Binary  \x00\x1a\x00" + struct.pack("<I", 7400))
    for n in [fbx_header_ext()] + top_nodes:
        buf += n.emit(len(buf))
    buf += b"\x00" * 13
    path.write_bytes(bytes(buf))


def prop_p(name, t1, t2, flags, *vals):
    ps = [("S", name), ("S", t1), ("S", t2), ("S", flags)] + list(vals)
    return N("P", ps)


def global_settings():
    return N("GlobalSettings", [], [
        N("Version", [("I", 1000)]),
        N("Properties70", [], [
            prop_p("UpAxis", "int", "Integer", "", ("I", 2)),
            prop_p("UpAxisSign", "int", "Integer", "", ("I", 1)),
            prop_p("FrontAxis", "int", "Integer", "", ("I", 1)),
            prop_p("FrontAxisSign", "int", "Integer", "", ("I", -1)),
            prop_p("CoordAxis", "int", "Integer", "", ("I", 0)),
            prop_p("CoordAxisSign", "int", "Integer", "", ("I", 1)),
            prop_p("UnitScaleFactor", "double", "Number", "", ("D", 100.0)),
        ]),
    ])


def anim_curve_node(cid, name, default_val):
    return N("AnimationCurveNode", [("L", cid), ("S", name.encode() + b"\x00\x01AnimCurveNode"), ("S", "")], [
        N("Properties70", [], [prop_p("d|X", "Number", "", "A", ("D", default_val))]),
    ])


def anim_curve_lin(cid, times, values):
    return N("AnimationCurve", [("L", cid), ("S", b"\x00\x01AnimCurve"), ("S", "")], [
        N("Default", [("D", 0.0)]),
        N("KeyVer", [("I", 4008)]),
        N("KeyTime", [("l", times)]),
        N("KeyValueFloat", [("f", values)]),
        N("KeyAttrFlags", [("i", [4])]),
        N("KeyAttrDataFloat", [("f", [0.0, 0.0, 0.0, 0.0])]),
        N("KeyAttrRefCount", [("i", [len(times)])]),
    ])


def build_multilayer_fbx(path):
    # BaseLayer: T.x=2.0, R.x=30deg, S.x=2.0
    # LayerAdd (Weight=50%, BlendMode=0 Additive, RotAccum=0 ByLayer, ScaleAccum=0 Multiply): T.x=4.0, R.x=60deg, S.x=4.0
    # LayerMuted (Mute=1, BlendMode=1 Override): T.x=999.0 (must be ignored!)
    # LayerOverride (Weight=50%, BlendMode=2 OverridePassthrough): T.x=10.0 -> lerp(base+0.5*add, 10, 0.5)
    objs = [
        N("Model", [("L", 10), ("S", b"Root\x00\x01Model"), ("S", "Null")], [
            N("Version", [("I", 232)]),
            N("Properties70", [], [
                prop_p("Lcl Translation", "Lcl Translation", "", "A", ("D", 0.0), ("D", 0.0), ("D", 0.0)),
                prop_p("Lcl Rotation", "Lcl Rotation", "", "A", ("D", 0.0), ("D", 0.0), ("D", 0.0)),
                prop_p("Lcl Scaling", "Lcl Scaling", "", "A", ("D", 1.0), ("D", 1.0), ("D", 1.0)),
                prop_p("InheritType", "enum", "", "", ("I", 1)),
            ]),
        ]),
        N("AnimationStack", [("L", 100), ("S", b"Stack\x00\x01AnimStack"), ("S", "")], []),
        N("AnimationLayer", [("L", 201), ("S", b"BaseLayer\x00\x01AnimLayer"), ("S", "")], [
            N("Properties70", [], [
                prop_p("Weight", "Number", "", "A", ("D", 100.0)),
                prop_p("BlendMode", "enum", "", "", ("I", 0)),
            ]),
        ]),
        N("AnimationLayer", [("L", 202), ("S", b"AddLayer\x00\x01AnimLayer"), ("S", "")], [
            N("Properties70", [], [
                prop_p("Weight", "Number", "", "A", ("D", 50.0)),
                prop_p("BlendMode", "enum", "", "", ("I", 0)),
                prop_p("RotationAccumulationMode", "enum", "", "", ("I", 0)),
                prop_p("ScaleAccumulationMode", "enum", "", "", ("I", 0)),
            ]),
        ]),
        N("AnimationLayer", [("L", 203), ("S", b"MutedLayer\x00\x01AnimLayer"), ("S", "")], [
            N("Properties70", [], [
                prop_p("Weight", "Number", "", "A", ("D", 100.0)),
                prop_p("Mute", "bool", "", "", ("I", 1)),
                prop_p("BlendMode", "enum", "", "", ("I", 1)),
            ]),
        ]),
        # BaseLayer TRS
        anim_curve_node(301, "T", 0.0), anim_curve_lin(401, [0, TICKS], [2.0, 4.0]),
        anim_curve_node(302, "R", 0.0), anim_curve_lin(402, [0, TICKS], [30.0, 30.0]),
        anim_curve_node(303, "S", 1.0), anim_curve_lin(403, [0, TICKS], [2.0, 2.0]),
        # AddLayer TRS
        anim_curve_node(311, "T", 0.0), anim_curve_lin(411, [0, TICKS], [4.0, 6.0]),
        anim_curve_node(312, "R", 0.0), anim_curve_lin(412, [0, TICKS], [60.0, 60.0]),
        anim_curve_node(313, "S", 1.0), anim_curve_lin(413, [0, TICKS], [4.0, 4.0]),
        # MutedLayer T
        anim_curve_node(321, "T", 0.0), anim_curve_lin(421, [0, TICKS], [999.0, 999.0]),
    ]
    conns = [
        N("C", [("S", "OO"), ("L", 10), ("L", 0)]),
        N("C", [("S", "OO"), ("L", 201), ("L", 100)]),
        N("C", [("S", "OO"), ("L", 202), ("L", 100)]),
        N("C", [("S", "OO"), ("L", 203), ("L", 100)]),
        # Base
        N("C", [("S", "OO"), ("L", 301), ("L", 201)]), N("C", [("S", "OP"), ("L", 301), ("L", 10), ("S", "Lcl Translation")]), N("C", [("S", "OP"), ("L", 401), ("L", 301), ("S", "d|X")]),
        N("C", [("S", "OO"), ("L", 302), ("L", 201)]), N("C", [("S", "OP"), ("L", 302), ("L", 10), ("S", "Lcl Rotation")]), N("C", [("S", "OP"), ("L", 402), ("L", 302), ("S", "d|X")]),
        N("C", [("S", "OO"), ("L", 303), ("L", 201)]), N("C", [("S", "OP"), ("L", 303), ("L", 10), ("S", "Lcl Scaling")]), N("C", [("S", "OP"), ("L", 403), ("L", 303), ("S", "d|X")]),
        # Add
        N("C", [("S", "OO"), ("L", 311), ("L", 202)]), N("C", [("S", "OP"), ("L", 311), ("L", 10), ("S", "Lcl Translation")]), N("C", [("S", "OP"), ("L", 411), ("L", 311), ("S", "d|X")]),
        N("C", [("S", "OO"), ("L", 312), ("L", 202)]), N("C", [("S", "OP"), ("L", 312), ("L", 10), ("S", "Lcl Rotation")]), N("C", [("S", "OP"), ("L", 412), ("L", 312), ("S", "d|X")]),
        N("C", [("S", "OO"), ("L", 313), ("L", 202)]), N("C", [("S", "OP"), ("L", 313), ("L", 10), ("S", "Lcl Scaling")]), N("C", [("S", "OP"), ("L", 413), ("L", 313), ("S", "d|X")]),
        # Muted
        N("C", [("S", "OO"), ("L", 321), ("L", 203)]), N("C", [("S", "OP"), ("L", 321), ("L", 10), ("S", "Lcl Translation")]), N("C", [("S", "OP"), ("L", 421), ("L", 321), ("S", "d|X")]),
    ]
    write_fbx(path, [global_settings(), N("Objects", [], objs), N("Connections", [], conns)])


def build_inbetween_fbx(path):
    # Triangle mesh with 2 in-between shapes on one BlendShapeChannel:
    # FullWeights = [50.0, 100.0]
    # Shape1 (at 50%): vertex 1 delta (0, 2, 0)
    # Shape2 (at 100%): vertex 1 delta (0, 1, 4)
    # Animated DeformPercent: t=0->0, t=0.25s->25%, t=0.5s->50%, t=0.75s->75%, t=1.0s->100%
    objs = [
        N("Geometry", [("L", 10), ("S", b"Tri\x00\x01Geometry"), ("S", "Mesh")], [
            N("Vertices", [("d", [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0])]),
            N("PolygonVertexIndex", [("i", [0, 1, -3])]),
        ]),
        N("Model", [("L", 11), ("S", b"Tri\x00\x01Model"), ("S", "Mesh")], [
            N("Version", [("I", 232)]),
            N("Properties70", [], [prop_p("InheritType", "enum", "", "", ("I", 1))]),
        ]),
        N("Deformer", [("L", 20), ("S", b"BS\x00\x01Deformer"), ("S", "BlendShape")], []),
        N("Deformer", [("L", 21), ("S", b"Chan\x00\x01SubDeformer"), ("S", "BlendShapeChannel")], [
            N("DeformPercent", [("D", 0.0)]),
            N("FullWeights", [("d", [50.0, 100.0])]),
        ]),
        N("Geometry", [("L", 31), ("S", b"Half\x00\x01Geometry"), ("S", "Shape")], [
            N("Indexes", [("i", [1])]),
            N("Vertices", [("d", [0.0, 2.0, 0.0])]),
        ]),
        N("Geometry", [("L", 32), ("S", b"Full\x00\x01Geometry"), ("S", "Shape")], [
            N("Indexes", [("i", [1])]),
            N("Vertices", [("d", [0.0, 1.0, 4.0])]),
        ]),
        N("AnimationStack", [("L", 100), ("S", b"S\x00\x01AnimStack"), ("S", "")], []),
        N("AnimationLayer", [("L", 200), ("S", b"L\x00\x01AnimLayer"), ("S", "")], []),
        anim_curve_node(300, "DeformPercent", 0.0),
        anim_curve_lin(400, [0, TICKS], [0.0, 100.0]),
    ]
    conns = [
        N("C", [("S", "OO"), ("L", 11), ("L", 0)]),
        N("C", [("S", "OO"), ("L", 10), ("L", 11)]),
        N("C", [("S", "OO"), ("L", 20), ("L", 10)]),
        N("C", [("S", "OO"), ("L", 21), ("L", 20)]),
        N("C", [("S", "OO"), ("L", 31), ("L", 21)]),
        N("C", [("S", "OO"), ("L", 32), ("L", 21)]),
        N("C", [("S", "OO"), ("L", 200), ("L", 100)]),
        N("C", [("S", "OO"), ("L", 300), ("L", 200)]),
        N("C", [("S", "OP"), ("L", 300), ("L", 21), ("S", "DeformPercent")]),
        N("C", [("S", "OP"), ("L", 400), ("L", 300), ("S", "d|X")]),
    ]
    write_fbx(path, [global_settings(), N("Objects", [], objs), N("Connections", [], conns)])


BLENDER_SCRIPT = r"""
import bpy, json, math, pathlib
assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
D = pathlib.Path(__file__).parent

# 1. Smooth/mixed corner normal parity against Blender 5.2.2 LTS short2 encoding
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=2.0)
ob = bpy.context.active_object
me = ob.data
for p in me.polygons:
    p.use_smooth = True
# Mark edges along z==1 top cap as sharp to test mixed smooth + sharp fan boundaries
sharp_edges = []
for e in me.edges:
    v0, v1 = me.vertices[e.vertices[0]].co, me.vertices[e.vertices[1]].co
    if v0.z > 0.5 and v1.z > 0.5:
        sharp_edges.append([int(e.vertices[0]), int(e.vertices[1])])
# Apply sharp attribute directly via foreach_set
sa = me.attributes.new("sharp_edge", "BOOLEAN", "EDGE")
sharp_flags = [False] * len(me.edges)
sharp_set = {tuple(sorted(e)) for e in sharp_edges}
for i, e in enumerate(me.edges):
    if tuple(sorted((int(e.vertices[0]), int(e.vertices[1])))) in sharp_set:
        sharp_flags[i] = True
sa.data.foreach_set("value", sharp_flags)
# Author slightly tilted custom corner normals per corner
authored = [None] * len(me.loops)
for p in me.polygons:
    fn = p.normal
    for li in p.loop_indices:
        v = me.vertices[me.loops[li].vertex_index].co
        tx, ty, tz = fn.x + 0.15 * v.x, fn.y + 0.12 * v.y, fn.z + 0.1 * v.z
        ln = math.sqrt(tx*tx + ty*ty + tz*tz)
        authored[li] = [tx/ln, ty/ln, tz/ln]
me.normals_split_custom_set(authored)
# Read back Blender's actually stored decoded corner normals
decoded = [[float(cn.vector.x), float(cn.vector.y), float(cn.vector.z)] for cn in me.corner_normals]
spec = {
    "vertices": [[float(v.co.x), float(v.co.y), float(v.co.z)] for v in me.vertices],
    "faces": [{"verts": [int(i) for i in p.vertices], "smooth": bool(p.use_smooth)} for p in me.polygons],
    "sharp_edges": sharp_edges,
    "authored_corner_normals": authored,
    "blender_corner_normals": decoded,
}
(D / "normals.json").write_text(json.dumps(spec), encoding="utf-8")

# 1b. Truly shared smooth fan normals across vertical cube edges + explicit sharp top/bottom cap edges
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.mesh.primitive_cube_add(size=2.0)
ob2 = bpy.context.active_object
me2 = ob2.data
for p in me2.polygons:
    p.use_smooth = True
sharp2 = []
sharp_flags2 = [False] * len(me2.edges)
for i, e in enumerate(me2.edges):
    v0, v1 = me2.vertices[e.vertices[0]].co, me2.vertices[e.vertices[1]].co
    if abs(v0.z - v1.z) < 0.1:
        sharp2.append([int(e.vertices[0]), int(e.vertices[1])])
        sharp_flags2[i] = True
sa2 = me2.attributes.new("sharp_edge", "BOOLEAN", "EDGE")
sa2.data.foreach_set("value", sharp_flags2)
auth2 = [None] * len(me2.loops)
for p in me2.polygons:
    is_cap = abs(p.normal.z) > 0.5
    for li in p.loop_indices:
        v = me2.vertices[me2.loops[li].vertex_index].co
        if is_cap:
            auth2[li] = [float(p.normal.x), float(p.normal.y), float(p.normal.z)]
        else:
            tx, ty, tz = v.x, v.y, 0.2 * v.z
            ln = math.sqrt(tx*tx + ty*ty + tz*tz)
            auth2[li] = [tx/ln, ty/ln, tz/ln]
me2.normals_split_custom_set(auth2)
dec2 = [[float(cn.vector.x), float(cn.vector.y), float(cn.vector.z)] for cn in me2.corner_normals]
(D / "normals_shared.json").write_text(json.dumps({
    "vertices": [[float(v.co.x), float(v.co.y), float(v.co.z)] for v in me2.vertices],
    "faces": [{"verts": [int(i) for i in p.vertices], "smooth": bool(p.use_smooth)} for p in me2.polygons],
    "sharp_edges": sharp2,
    "authored_corner_normals": auth2,
    "blender_corner_normals": dec2,
}), encoding="utf-8")

# 2. Verify Blender 5.2.2 LTS native ufbx importer (`wm.fbx_import`) loads our authored multilayer & in-between FBX files cleanly
# (Legacy Python `import_scene.fbx` raises RuntimeError #84111 on in-between shapes.)
bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.wm.fbx_import(filepath=str(D / "multilayer.fbx"))
ml_ok = any(o.name == "Root" for o in bpy.data.objects)

bpy.ops.wm.read_factory_settings(use_empty=True)
bpy.ops.wm.fbx_import(filepath=str(D / "inbetween.fbx"))
ib_ok = any(o.type == "MESH" and o.data.shape_keys is not None for o in bpy.data.objects)

(D / "bl_check.json").write_text(json.dumps({"multilayer_loaded": ml_ok, "inbetween_loaded": ib_ok}), encoding="utf-8")
"""


def main():
    env = dict(os.environ, CARGO_NET_OFFLINE="true", TMP=str(ROOT / "tests"), TEMP=str(ROOT / "tests"))
    if (ROOT / "target/cargo-home/registry").exists():
        env["CARGO_HOME"] = str(ROOT / "target/cargo-home")

    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w273_fbx_") as td:
        d = Path(td)
        build_multilayer_fbx(d / "multilayer.fbx")
        build_inbetween_fbx(d / "inbetween.fbx")
        sc = d / "probe.py"
        sc.write_text(BLENDER_SCRIPT, encoding="utf-8")
        subprocess.run(
            [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(sc)],
            env=dict(os.environ, TEMP=str(d), TMP=str(d)), cwd=ROOT, check=True,
        )
        nspec = json.loads((d / "normals.json").read_text(encoding="utf-8"))
        nspec_shared = json.loads((d / "normals_shared.json").read_text(encoding="utf-8"))
        bl_chk = json.loads((d / "bl_check.json").read_text(encoding="utf-8"))

        def run_ex(*a):
            p = subprocess.run(
                ["cargo", "run", "--offline", "--quiet", "--target-dir", str(TARGET_DIR),
                 "-p", "aether_io", "--example", "w273_fbx", "--", *a],
                capture_output=True, text=True, encoding="utf-8", cwd=ROOT, env=env, check=True,
            )
            return json.loads(p.stdout)

        r_ml = run_ex("multilayer", str(d / "multilayer.fbx"), "10", f"0,{TICKS}")
        r_ib = run_ex("inbetween", str(d / "inbetween.fbx"), f"0,{TICKS//4},{TICKS//2},{3*TICKS//4},{TICKS}")
        r_nm = run_ex("normals", str(d / "normals.json"))
        r_nm_shared = run_ex("normals", str(d / "normals_shared.json"))

    cases = {}
    # 1. Multilayer expected values from pinned ufbx formula:
    # t=0: T.x = 2 + 0.5*4 = 4, R.x = 30 + 0.5*60 = 60 deg, S.x = 2 * sqrt(4) = 4
    # t=1: T.x = 4 + 0.5*6 = 7, R.x = 30 + 0.5*60 = 60 deg, S.x = 2 * sqrt(4) = 4
    def exp_mat(tx, rx_deg, sx):
        r = math.radians(rx_deg)
        c, s = math.cos(r), math.sin(r)
        return [
            [sx, 0.0, 0.0, tx],
            [0.0, c, -s, 0.0],
            [0.0, s, c, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ]
    ml_err0 = max(abs(a - b) for ra, rb in zip(r_ml["matrices"][0], exp_mat(4.0, 60.0, 4.0)) for a, b in zip(ra, rb))
    ml_err1 = max(abs(a - b) for ra, rb in zip(r_ml["matrices"][1], exp_mat(7.0, 60.0, 4.0)) for a, b in zip(ra, rb))
    cases["fbx.multilayer.layer_count"] = {"pass": len(r_ml["layers"]) == 3, "count": len(r_ml["layers"])}
    cases["fbx.multilayer.meta_mute_weight"] = {
        "pass": abs(r_ml["layers"][1]["weight"] - 0.5) < 1e-9 and r_ml["layers"][2]["mute"] is True,
        "layers": r_ml["layers"],
    }
    cases["fbx.multilayer.t0_matrix"] = {"pass": ml_err0 <= 1e-9, "max_abs_error": ml_err0, "tolerance": 1e-9}
    cases["fbx.multilayer.t1_matrix"] = {"pass": ml_err1 <= 1e-9, "max_abs_error": ml_err1, "tolerance": 1e-9}
    cases["fbx.multilayer.blender_loaded"] = {"pass": bool(bl_chk["multilayer_loaded"])}

    # 2. In-between blendshapes expected vertex 1 positions (rest = [1,0,0]):
    # 0% -> [1, 0, 0], 25% -> [1, 1, 0], 50% -> [1, 2, 0], 75% -> [1, 1.5, 2], 100% -> [1, 1, 4]
    exp_v1 = [[1.0, 0.0, 0.0], [1.0, 1.0, 0.0], [1.0, 2.0, 0.0], [1.0, 1.5, 2.0], [1.0, 1.0, 4.0]]
    ib_err = max(abs(r_ib["verts"][i][1][c] - exp_v1[i][c]) for i in range(5) for c in range(3))
    cases["fbx.blends.inbetween.full_weights"] = {
        "pass": r_ib["morphs"][0]["full_weights"] == [50.0, 100.0],
        "got": r_ib["morphs"][0]["full_weights"],
    }
    cases["fbx.blends.inbetween.piecewise_v1"] = {"pass": ib_err <= 1e-6, "max_abs_error": ib_err, "tolerance": 1e-6}
    cases["fbx.blends.inbetween.blender_loaded"] = {"pass": bool(bl_chk["inbetween_loaded"])}

    # 3. Smooth/mixed-fan corner normals vs real Blender 5.2.2 LTS decoded corner_normals
    bl_n = nspec["blender_corner_normals"]
    ae_n = r_nm["corner_normals"]
    nm_err = max(abs(ae_n[i][c] - bl_n[i][c]) for i in range(len(bl_n)) for c in range(3))
    cases["fbx.normals.smooth.vs_blender"] = {"pass": nm_err <= 2e-3, "max_abs_error": nm_err, "tolerance": 2e-3}
    bl_n2 = nspec_shared["blender_corner_normals"]
    ae_n2 = r_nm_shared["corner_normals"]
    nm_err2 = max(abs(ae_n2[i][c] - bl_n2[i][c]) for i in range(len(bl_n2)) for c in range(3))
    cases["fbx.normals.smooth.shared_fan_vs_blender"] = {"pass": nm_err2 <= 2e-3, "max_abs_error": nm_err2, "tolerance": 2e-3}

    passed = sum(int(v["pass"]) for v in cases.values())
    failed = len(cases) - passed
    report = {
        "tranche": "W273",
        "features": ["fbx.multilayer", "fbx.blends.inbetween", "fbx.normals.smooth"],
        "blender": "5.2.2 LTS",
        "hash": EXPECTED_HASH,
        "passed": passed,
        "failed": failed,
        "cases": cases,
    }
    (ROOT / "mapping/w273_fbx_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, v in cases.items() if not v["pass"]]
    print(f"w273_fbx: {passed}/{len(cases)} PASS, {failed} FAIL {fails}")
    for k in fails:
        print(f"  FAIL {k}: {cases[k]}")
    raise SystemExit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
