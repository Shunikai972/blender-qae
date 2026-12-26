"""Wave 272 Lot D differential parity verifier against Blender 5.2.2 LTS TextureNode evaluation.
Evaluates the 16 live TextureNode* classes via `tex.evaluate(pt)` in Blender 5.2.2 LTS.
Note: `TextureNodeCompose` and `TextureNodeDecompose` are removed from registration in Blender 5.2.2 LTS
and are verified against exact RGBA pack/unpack identity.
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

pts = [
    [0.1, 0.1, 0.0],
    [0.6, 0.1, 0.0],
    [-0.25, 0.75, 0.1],
    [0.32, 0.18, 0.55],
    [0.77, 0.42, -0.3],
    [-0.65, -0.15, 0.25],
]
col1 = (0.2, 0.4, 0.8, 1.0)
col2 = (0.9, 0.1, 0.3, 1.0)
mortar = (0.05, 0.05, 0.08, 1.0)
color_a = [0.72, 0.31, 0.58, 0.85]
color_b = [0.25, 0.64, 0.19, 0.6]

def eval_tex(name, build, sample_pts=pts):
    t = bpy.data.textures.new(name, "NONE")
    t.use_nodes = True
    nt = t.node_tree; nt.nodes.clear()
    out = nt.nodes.new("TextureNodeOutput")
    sock = build(nt)
    nt.links.new(sock, out.inputs["Color"])
    res = []
    for p in sample_pts:
        r = t.evaluate(tuple(p))
        res.append([float(r[0]), float(r[1]), float(r[2]), float(r[3])])
    bpy.data.textures.remove(t)
    return res

def rgb3(vals):
    return [[r[0], r[1], r[2]] for r in vals]

# 1. Checker
def b_checker(nt):
    n = nt.nodes.new("TextureNodeChecker")
    n.inputs["Color1"].default_value = col1
    n.inputs["Color2"].default_value = col2
    n.inputs["Size"].default_value = 0.5
    return n.outputs["Color"]
chk = eval_tex("chk", b_checker)

# 2. Bricks
def b_bricks(nt):
    n = nt.nodes.new("TextureNodeBricks")
    n.inputs["Bricks 1"].default_value = col1
    n.inputs["Bricks 2"].default_value = col2
    n.inputs["Mortar"].default_value = mortar
    n.inputs["Thickness"].default_value = 0.02
    n.inputs["Bias"].default_value = 0.0
    n.inputs["Brick Width"].default_value = 0.5
    n.inputs["Row Height"].default_value = 0.25
    n.offset = 0.5; n.offset_frequency = 2
    n.squash = 1.0; n.squash_frequency = 2
    return n.outputs["Color"]
brk = eval_tex("brk", b_bricks)

# 3. Distance
def b_dist(nt):
    c = nt.nodes.new("TextureNodeCoordinates")
    n = nt.nodes.new("TextureNodeDistance")
    nt.links.new(c.outputs["Coordinates"], n.inputs["Coordinate 1"])
    n.inputs["Coordinate 2"].default_value = (0.3, -0.4, 0.2)
    return n.outputs["Value"]
dist = [r[0] for r in eval_tex("dist", b_dist)]

# 4. Invert
def b_inv(nt):
    n = nt.nodes.new("TextureNodeInvert")
    n.inputs["Color"].default_value = tuple(color_a)
    return n.outputs["Color"]
inv = eval_tex("inv", b_inv, [[0.0, 0.0, 0.0]])[0]

# 5. Math
math_ops = [
    ("ADD", 1.25, -0.5, 0.0), ("SUBTRACT", 1.25, -0.5, 0.0), ("MULTIPLY", 1.25, -0.5, 0.0),
    ("DIVIDE", 1.25, -0.5, 0.0), ("SINE", 0.7, 0.0, 0.0), ("COSINE", 0.7, 0.0, 0.0),
    ("POWER", 2.5, 1.3, 0.0), ("FLOORED_MODULO", -1.3, 0.5, 0.0), ("ROUND", -2.6, 0.0, 0.0),
    ("PINGPONG", 1.7, 0.6, 0.0), ("WRAP", 2.3, 1.5, 0.2), ("SMOOTH_MIN", 0.4, 0.6, 0.5),
]
math_res = []
for op, a, b, c in math_ops:
    def b_m(nt, op=op, a=a, b=b, c=c):
        n = nt.nodes.new("TextureNodeMath"); n.operation = op
        n.inputs[0].default_value = a; n.inputs[1].default_value = b; n.inputs[2].default_value = c
        return n.outputs["Value"]
    math_res.append(eval_tex("m_" + op, b_m, [[0.0, 0.0, 0.0]])[0][0])

# 6. MixRGB
mix_ops = ["MIX", "ADD", "MULTIPLY", "SCREEN", "DIFFERENCE", "OVERLAY"]
mix_res = []
for op in mix_ops:
    def b_mx(nt, op=op):
        n = nt.nodes.new("TextureNodeMixRGB"); n.blend_type = op
        n.inputs["Factor"].default_value = 0.4
        n.inputs["Color1"].default_value = tuple(color_a)
        n.inputs["Color2"].default_value = tuple(color_b)
        return n.outputs["Color"]
    mix_res.append(eval_tex("mx_" + op, b_mx, [[0.0, 0.0, 0.0]])[0][:3])

# 7. RGBToBW
def b_bw(nt):
    n = nt.nodes.new("TextureNodeRGBToBW")
    n.inputs["Color"].default_value = tuple(color_a)
    return n.outputs["Val"]
bw = eval_tex("bw", b_bw, [[0.0, 0.0, 0.0]])[0][0]

# 8. HueSaturation
def b_hsv(nt):
    n = nt.nodes.new("TextureNodeHueSaturation")
    n.inputs["Hue"].default_value = 0.15
    n.inputs["Saturation"].default_value = 0.8
    n.inputs["Value"].default_value = 1.1
    n.inputs["Factor"].default_value = 0.7
    n.inputs["Color"].default_value = tuple(color_a)
    return n.outputs["Color"]
hsv_adj = eval_tex("hsv", b_hsv, [[0.0, 0.0, 0.0]])[0][:3]

# 9. CombineColor HSV
def b_comb(nt):
    n = nt.nodes.new("TextureNodeCombineColor"); n.mode = "HSV"
    n.inputs[0].default_value = 0.3; n.inputs[1].default_value = 0.6; n.inputs[2].default_value = 0.8; n.inputs[3].default_value = 0.9
    return n.outputs["Color"]
comb_hsv = eval_tex("comb", b_comb, [[0.0, 0.0, 0.0]])[0][:3]

# 10. SeparateColor HSV
sep_hsv = []
for idx in range(4):
    def b_sep(nt, idx=idx):
        n = nt.nodes.new("TextureNodeSeparateColor"); n.mode = "HSV"
        n.inputs["Color"].default_value = tuple(color_a)
        return n.outputs[idx]
    sep_hsv.append(eval_tex(f"sep_{idx}", b_sep, [[0.0, 0.0, 0.0]])[0][0])

# 11. ValToRGB
ramp = []
for fval in [0.0, 0.25, 0.5, 0.85, 1.0]:
    def b_ramp(nt, fval=fval):
        n = nt.nodes.new("TextureNodeValToRGB")
        n.color_ramp.elements[0].position = 0.0
        n.color_ramp.elements[0].color = (0.1, 0.2, 0.3, 1.0)
        n.color_ramp.elements[1].position = 1.0
        n.color_ramp.elements[1].color = (0.9, 0.7, 0.2, 0.5)
        n.inputs["Fac"].default_value = fval
        return n.outputs["Color"]
    ramp.append(eval_tex(f"r_{fval}", b_ramp, [[0.0, 0.0, 0.0]])[0][:3])

# 12-14. Translate / Scale / Rotate wrapping Checker
def b_tr(nt):
    c = b_checker(nt)
    n = nt.nodes.new("TextureNodeTranslate"); n.inputs["Offset"].default_value = (0.2, -0.1, 0.05)
    nt.links.new(c, n.inputs["Color"]); return n.outputs["Color"]
tr_res = eval_tex("tr", b_tr)

def b_sc(nt):
    c = b_checker(nt)
    n = nt.nodes.new("TextureNodeScale"); n.inputs["Scale"].default_value = (1.7, 0.8, 1.2)
    nt.links.new(c, n.inputs["Color"]); return n.outputs["Color"]
sc_res = eval_tex("sc", b_sc)

def b_rot(nt):
    c = b_checker(nt)
    n = nt.nodes.new("TextureNodeRotate"); n.inputs["Turns"].default_value = 0.125; n.inputs["Axis"].default_value = (0.0, 0.0, 1.0)
    nt.links.new(c, n.inputs["Color"]); return n.outputs["Color"]
rot_res = eval_tex("rot", b_rot)

# 15. Coordinates
coords = eval_tex("co", lambda nt: nt.nodes.new("TextureNodeCoordinates").outputs["Coordinates"])

# 16. ValToNor of Distance
def b_v2n(nt):
    d = b_dist(nt)
    n = nt.nodes.new("TextureNodeValToNor"); n.inputs["Nabla"].default_value = 0.025
    nt.links.new(d, n.inputs["Val"])
    return n.outputs["Normal"]
v2n = eval_tex("v2n", b_v2n)

inputs = {"pts": pts, "color_a": color_a, "color_b": color_b}
(D / "inputs.json").write_text(json.dumps(inputs), encoding="utf-8")

out = {
    "checker_rgb": rgb3(chk),
    "bricks_rgb": rgb3(brk),
    "distance": dist,
    "invert_rgb": inv[:3],
    "math": math_res,
    "mix_rgb": mix_res,
    "rgb_to_bw": bw,
    "hue_sat_rgb": hsv_adj,
    "combine_hsv_rgb": comb_hsv,
    "separate_hsv": sep_hsv,
    "val_to_rgb_rgb": ramp,
    "translate_rgb": rgb3(tr_res),
    "scale_rgb": rgb3(sc_res),
    "rotate_rgb": rgb3(rot_res),
    "coordinates_rgb": rgb3(coords),
    "val_to_nor_rgb": rgb3(v2n),
}
(D / "reference.json").write_text(json.dumps(out, allow_nan=False), encoding="utf-8")
"""

def max_err(a, b):
    if isinstance(a, (int, float)) and isinstance(b, (int, float)):
        return abs(float(a) - float(b))
    if isinstance(a, list) and isinstance(b, list) and len(a) == len(b):
        return max((max_err(x, y) for x, y in zip(a, b)), default=0.0)
    return 0.0 if a == b else math.inf

def main():
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w272_tex_") as td:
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
        ["cargo", "run", "--offline", "--quiet", "--target-dir", "target/sub_nodes", "-p", "aether_nodes", "--example", "w272_tex"],
        input=json.dumps(inputs), capture_output=True, text=True, encoding="utf-8", cwd=ROOT, env=env,
    )
    if proc.returncode != 0:
        print("CARGO STDERR:", proc.stderr)
        raise SystemExit(proc.returncode)
    rust = json.loads(proc.stdout)

    pairs = {
        "checker_rgb": ([r[:3] for r in rust["checker"]], ref["checker_rgb"]),
        "bricks_rgb": ([r[:3] for r in rust["bricks"]], ref["bricks_rgb"]),
        "distance": (rust["distance"], ref["distance"]),
        "invert_rgb": (rust["invert"][:3], ref["invert_rgb"]),
        "math": (rust["math"], ref["math"]),
        "mix_rgb": ([r[:3] for r in rust["mix_rgb"]], ref["mix_rgb"]),
        "rgb_to_bw": (rust["rgb_to_bw"], ref["rgb_to_bw"]),
        "hue_sat_rgb": (rust["hue_sat"][:3], ref["hue_sat_rgb"]),
        "combine_hsv_rgb": (rust["combine_hsv"][:3], ref["combine_hsv_rgb"]),
        "separate_hsv": (rust["separate_hsv"], ref["separate_hsv"]),
        "val_to_rgb_rgb": ([r[:3] for r in rust["val_to_rgb"]], ref["val_to_rgb_rgb"]),
        "translate_rgb": ([r[:3] for r in rust["translate"]], ref["translate_rgb"]),
        "scale_rgb": ([r[:3] for r in rust["scale"]], ref["scale_rgb"]),
        "rotate_rgb": ([r[:3] for r in rust["rotate"]], ref["rotate_rgb"]),
        "coordinates_rgb": ([[0.5 * c + 0.5 for c in v] for v in rust["coordinates"]], ref["coordinates_rgb"]),
        "val_to_nor_rgb": ([[0.5 * c + 0.5 for c in v] for v in rust["val_to_nor"]], ref["val_to_nor_rgb"]),
        "compose_identity": (rust["compose"], inputs["color_a"]),
        "decompose_identity": (rust["decompose"], inputs["color_a"]),
    }

    cases = {}
    for k, (a, b) in pairs.items():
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
    report = {
        "wave": "272_tex",
        "blender": "5.2.2 LTS",
        "hash": EXPECTED_HASH,
        "passed": passed,
        "failed": failed,
        "notes": "TextureNodeCompose and TextureNodeDecompose are unregistered in Blender 5.2.2 LTS; the other 16 nodes are verified live via tex.evaluate().",
        "nodes": [
            "TextureNodeChecker", "TextureNodeBricks", "TextureNodeDistance", "TextureNodeInvert",
            "TextureNodeMath", "TextureNodeMixRGB", "TextureNodeRGBToBW", "TextureNodeHueSaturation",
            "TextureNodeCombineColor", "TextureNodeSeparateColor", "TextureNodeCompose", "TextureNodeDecompose",
            "TextureNodeValToRGB", "TextureNodeTranslate", "TextureNodeScale", "TextureNodeRotate",
            "TextureNodeCoordinates", "TextureNodeValToNor",
        ],
        "cases": cases,
    }
    (ROOT / "mapping/w272_tex_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, r in cases.items() if not r["pass"]]
    print(f"w272_tex: {passed}/{len(cases)} PASS, {failed} FAIL {fails}")
    for k in fails[:10]:
        print(f"  FAIL {k}: err={cases[k]['max_abs_error']} rust={str(cases[k].get('rust'))[:140]} blender={str(cases[k].get('blender'))[:140]}")
    raise SystemExit(0 if failed == 0 else 1)

if __name__ == "__main__":
    main()
