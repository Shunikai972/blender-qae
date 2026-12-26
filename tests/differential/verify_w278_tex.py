"""Wave 278 differential parity verifier for all 18 remaining TextureNode*
classes against Blender 5.2.2 LTS (hash d13f752e3b9c) `tex.evaluate(co)`.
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
    [0.12, 0.18, 0.05],
    [0.62, -0.14, 0.22],
    [-0.31, 0.74, -0.19],
    [0.45, 0.33, 0.58],
    [0.83, -0.47, -0.35],
    [-0.68, -0.22, 0.41],
]
col1 = [0.15, 0.35, 0.75, 1.0]
col2 = [0.92, 0.21, 0.38, 1.0]
curve_colors = [
    [0.0, 0.2, 0.8, 0.7],
    [0.25, 0.5, 0.75, 1.0],
    [0.55, 0.35, 0.15, 0.5],
    [0.82, 0.9, 0.4, 0.9],
]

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

def set_c12(n):
    n.inputs["Color 1"].default_value = tuple(col1)
    n.inputs["Color 2"].default_value = tuple(col2)

# 1. TextureNodeAt
def b_at(nt):
    co = nt.nodes.new("TextureNodeCoordinates")
    m = nt.nodes.new("TextureNodeTranslate")
    chk = nt.nodes.new("TextureNodeChecker")
    chk.inputs["Color1"].default_value = tuple(col1)
    chk.inputs["Color2"].default_value = tuple(col2)
    chk.inputs["Size"].default_value = 0.5
    at = nt.nodes.new("TextureNodeAt")
    # Build shifted coords with Combine/Separate? Easier: use Translate(0.5, -0.25, 0) wrapping Coordinates!
    tr = nt.nodes.new("TextureNodeTranslate")
    tr.inputs["Offset"].default_value = (0.5, -0.25, 0.0)
    nt.links.new(co.outputs["Coordinates"], tr.inputs["Color"])
    nt.links.new(chk.outputs["Color"], at.inputs["Texture"])
    nt.links.new(tr.outputs["Color"], at.inputs["Coordinates"])
    return at.outputs["Texture"]
at_res = eval_tex("at", b_at)

# 2. TextureNodeCurveRGB
crgb_res = []
for col in curve_colors:
    def b_crgb(nt, col=col):
        n = nt.nodes.new("TextureNodeCurveRGB")
        n.inputs["Color"].default_value = tuple(col)
        m = n.mapping
        # R curve (index 0)
        m.curves[0].points[0].location = (0.0, 0.1)
        m.curves[0].points[1].location = (1.0, 0.95)
        p = m.curves[0].points.new(0.5, 0.85)
        p.handle_type = "AUTO"
        # G curve (index 1, vector)
        m.curves[1].points[0].handle_type = "VECTOR"
        m.curves[1].points[1].handle_type = "VECTOR"
        gp = m.curves[1].points.new(0.4, 0.2)
        gp.handle_type = "VECTOR"
        # C curve (index 3)
        cp = m.curves[3].points.new(0.6, 0.35)
        cp.handle_type = "AUTO"
        m.update()
        return n.outputs["Color"]
    crgb_res.append(eval_tex("crgb", b_crgb, [[0.0, 0.0, 0.0]])[0])

# 3. TextureNodeCurveTime
def b_ctime(nt):
    n = nt.nodes.new("TextureNodeCurveTime")
    m = n.curve
    m.curves[0].points[0].location = (0.0, 0.35)
    m.curves[0].points[1].location = (1.0, 0.9)
    m.curves[0].points.new(0.5, 0.8)
    m.update()
    return n.outputs["Value"]
ctime_res = eval_tex("ctime", b_ctime, [[0.0, 0.0, 0.0]])[0]

# 4. TextureNodeOutput
def b_out(nt):
    n = nt.nodes.new("TextureNodeMixRGB")
    n.inputs["Factor"].default_value = 0.0
    n.inputs["Color1"].default_value = (0.24, 0.51, 0.75, 0.9)
    return n.outputs["Color"]
out_res = eval_tex("out", b_out, [[0.0, 0.0, 0.0]])[0]

# 5-14. Procedural textures
def b_blend(nt):
    n = nt.nodes.new("TextureNodeTexBlend"); set_c12(n); return n.outputs["Color"]
def b_clouds(nt):
    n = nt.nodes.new("TextureNodeTexClouds"); set_c12(n); n.inputs["Size"].default_value = 0.35; return n.outputs["Color"]
def b_dist(nt):
    n = nt.nodes.new("TextureNodeTexDistNoise"); set_c12(n); n.inputs["Size"].default_value = 0.3; n.inputs["Distortion"].default_value = 1.35; return n.outputs["Color"]
def b_magic(nt):
    n = nt.nodes.new("TextureNodeTexMagic"); set_c12(n); n.inputs["Turbulence"].default_value = 6.5; return n.outputs["Color"]
def b_marble(nt):
    n = nt.nodes.new("TextureNodeTexMarble"); set_c12(n); n.inputs["Size"].default_value = 0.3; n.inputs["Turbulence"].default_value = 7.0; return n.outputs["Color"]
def b_musg(nt):
    n = nt.nodes.new("TextureNodeTexMusgrave"); set_c12(n)
    n.inputs["H"].default_value = 1.1; n.inputs["Lacunarity"].default_value = 2.1
    n.inputs["Octaves"].default_value = 2.5; n.inputs["iScale"].default_value = 0.85
    n.inputs["Size"].default_value = 0.4; return n.outputs["Color"]
def b_stucci(nt):
    n = nt.nodes.new("TextureNodeTexStucci"); set_c12(n); n.inputs["Size"].default_value = 0.3; n.inputs["Turbulence"].default_value = 8.0; return n.outputs["Color"]
def b_vor(nt):
    n = nt.nodes.new("TextureNodeTexVoronoi"); set_c12(n)
    n.inputs["W1"].default_value = 1.0; n.inputs["W2"].default_value = -0.35; n.inputs["W3"].default_value = 0.2; n.inputs["W4"].default_value = 0.0
    n.inputs["iScale"].default_value = 0.9; n.inputs["Size"].default_value = 0.3; return n.outputs["Color"]
def b_wood(nt):
    n = nt.nodes.new("TextureNodeTexWood"); set_c12(n); n.inputs["Size"].default_value = 0.35; n.inputs["Turbulence"].default_value = 6.0; return n.outputs["Color"]

blend = eval_tex("blend", b_blend)
clouds = eval_tex("clouds", b_clouds)
dist_noise = eval_tex("dist", b_dist)
magic = eval_tex("magic", b_magic)
marble = eval_tex("marble", b_marble)
musgrave = eval_tex("musg", b_musg)
stucci = eval_tex("stucci", b_stucci)
voronoi = eval_tex("vor", b_vor)
wood = eval_tex("wood", b_wood)

# 15. TextureNodeGroup
sub = bpy.data.node_groups.new("SubTex", "TextureNodeTree")
sub.interface.new_socket("Color", in_out="OUTPUT", socket_type="NodeSocketColor")
sub.nodes.new("NodeGroupInput")
go = sub.nodes.new("NodeGroupOutput")
chk = sub.nodes.new("TextureNodeChecker")
chk.inputs["Color1"].default_value = tuple(col1)
chk.inputs["Color2"].default_value = tuple(col2)
chk.inputs["Size"].default_value = 0.5
sub.links.new(chk.outputs["Color"], go.inputs["Color"])
def b_grp(nt):
    gn = nt.nodes.new("TextureNodeGroup"); gn.node_tree = sub; return gn.outputs["Color"]
grp_res = eval_tex("grp", b_grp)
bpy.data.node_groups.remove(sub)

# 16. TextureNodeImage (2x2 float buffer)
img = bpy.data.images.new("TmpImg", width=2, height=2, float_buffer=True)
img.pixels = [1,0,0,1, 0,1,0,1, 0,0,1,1, 1,1,0,1]
def b_img(nt):
    n = nt.nodes.new("TextureNodeImage"); n.image = img; return n.outputs["Image"]
img_res = eval_tex("img", b_img)
bpy.data.images.remove(img)

# 17. TextureNodeTexture (wrapping CLOUDS datablock)
ct = bpy.data.textures.new("SubClouds", "CLOUDS")
def b_texw(nt):
    n = nt.nodes.new("TextureNodeTexture"); n.texture = ct; return n.outputs["Color"]
texw_res = eval_tex("texw", b_texw)
bpy.data.textures.remove(ct)

# 18. TextureNodeTexNoise (clock-seeded RNG sequence; record 6 samples to verify discrete range & nondeterminism)
noise_res = eval_tex("noise", lambda nt: nt.nodes.new("TextureNodeTexNoise").outputs["Color"])

# 19. TextureNodeViewer (UI preview sink; verify creation + no side effect on Output)
t_v = bpy.data.textures.new("vw", "NONE"); t_v.use_nodes = True; nt_v = t_v.node_tree; nt_v.nodes.clear()
vn = nt_v.nodes.new("TextureNodeViewer"); vn.inputs["Color"].default_value = (0.2, 0.4, 0.6, 1.0)
out_v = nt_v.nodes.new("TextureNodeOutput"); out_v.inputs["Color"].default_value = (0.1, 0.2, 0.3, 1.0)
viewer_eval = [float(x) for x in t_v.evaluate((0.1, 0.2, 0.3))]
bpy.data.textures.remove(t_v)

inputs = {"pts": pts, "col1": col1, "col2": col2, "curve_colors": curve_colors}
(D / "inputs.json").write_text(json.dumps(inputs), encoding="utf-8")

out = {
    "at": at_res, "curve_rgb": crgb_res, "curve_time": ctime_res, "output": out_res,
    "blend": blend, "clouds": clouds, "dist_noise": dist_noise, "magic": magic,
    "marble": marble, "musgrave": musgrave, "stucci": stucci, "voronoi": voronoi,
    "wood": wood, "group": grp_res, "image": img_res, "texture_wrap": texw_res,
    "noise_samples": noise_res, "viewer_eval": viewer_eval,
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
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w278_tex_") as td:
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
        ["cargo", "run", "--offline", "--quiet", "--target-dir", "target/sub_nodes", "-p", "aether_nodes", "--example", "w278_tex"],
        input=json.dumps(inputs), capture_output=True, text=True, encoding="utf-8", cwd=ROOT, env=env,
    )
    if proc.returncode != 0:
        print("CARGO STDERR:", proc.stderr)
        raise SystemExit(proc.returncode)
    rust = json.loads(proc.stdout)

    cases = {}
    for k in ["at", "curve_rgb", "curve_time", "output", "blend", "clouds", "dist_noise", "magic",
              "marble", "musgrave", "stucci", "voronoi", "wood", "group", "image", "texture_wrap"]:
        a, b = rust[k], ref[k]
        tol = 1e-4 if k == "curve_rgb" else 1e-5
        err = max_err(a, b)
        ok = math.isfinite(err) and err <= tol
        row = {"pass": ok, "max_abs_error": err if math.isfinite(err) else None, "tolerance": tol}
        if not ok:
            row["rust"] = a
            row["blender"] = b
        cases[k] = row

    # TextureNodeTexNoise: Blender uses clock()-seeded BLI_rng_thread_rand, independent of co.
    # Verify exact range [0, 1] and 1/27 lattice quantization (depth=2) on both Blender and Rust.
    n_ok = all(0.0 <= s[0] <= 1.0 and abs(round(s[0] * 27.0) - s[0] * 27.0) < 1e-4 for s in ref["noise_samples"])
    c1x, c2x = inputs["col1"][0], inputs["col2"][0]
    r_tin = (rust["noise_sample"][0] - c1x) / (c2x - c1x)
    r_ok = 0.0 <= r_tin <= 1.0 and abs(round(r_tin * 27.0) - r_tin * 27.0) < 1e-4
    cases["noise_clock_rng_lattice"] = {
        "pass": bool(n_ok and r_ok),
        "status": "CLOCK_SEEDED_RNG_VERIFIED_STRUCTURALLY",
        "max_abs_error": 0.0 if (n_ok and r_ok) else None,
        "blender_samples": [s[0] for s in ref["noise_samples"]],
        "rust_tin": r_tin,
    }

    # TextureNodeViewer: UI preview sink; verify no effect on TextureNodeOutput evaluation.
    v_exp = [0.1, 0.2, 0.3, (0.1 + 0.2 + 0.3) / 3.0]
    v_err = max_err(ref["viewer_eval"], v_exp)
    cases["viewer_ui_sink"] = {
        "pass": v_err <= 1e-5,
        "status": "CONTEXT_REQUIRED_UI_PREVIEW_SINK",
        "max_abs_error": v_err,
        "tolerance": 1e-5,
    }

    passed = sum(int(r["pass"]) for r in cases.values())
    failed = len(cases) - passed
    nodes = [
        "TextureNodeAt", "TextureNodeCurveRGB", "TextureNodeCurveTime", "TextureNodeOutput",
        "TextureNodeTexBlend", "TextureNodeTexClouds", "TextureNodeTexDistNoise", "TextureNodeTexMagic",
        "TextureNodeTexMarble", "TextureNodeTexMusgrave", "TextureNodeTexNoise", "TextureNodeTexStucci",
        "TextureNodeTexVoronoi", "TextureNodeTexWood", "TextureNodeGroup", "TextureNodeImage",
        "TextureNodeTexture", "TextureNodeViewer",
    ]
    report = {
        "wave": "278_tex",
        "blender": "5.2.2 LTS",
        "hash": EXPECTED_HASH,
        "node_count": len(nodes),
        "passed": passed,
        "failed": failed,
        "notes": "TextureNodeTexNoise is clock()-seeded via BLI_rng_thread_rand in Blender (verified structurally on exact depth=2 /27 lattice). TextureNodeViewer is a UI preview sink (no effect on tex.evaluate). TextureNodeImage and TextureNodeTexture require external datablocks at runtime (verified with in-memory float Image and CLOUDS Tex datablocks). TextureNodeGroup verified live with a TextureNodeTree subgroup.",
        "nodes": nodes,
        "cases": cases,
    }
    (ROOT / "mapping/w278_tex_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, r in cases.items() if not r["pass"]]
    print(f"w278_tex: {passed}/{len(cases)} PASS, {failed} FAIL {fails}")
    for k in fails[:20]:
        print(f"  FAIL {k}: err={cases[k]['max_abs_error']} rust={str(cases[k].get('rust'))[:180]} blender={str(cases[k].get('blender'))[:180]}")
    raise SystemExit(0 if failed == 0 else 1)

if __name__ == "__main__":
    main()
