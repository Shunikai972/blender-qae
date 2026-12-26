"""Wave 266 differential parity verifier for Blender 5.2.2 LTS compositor nodes
(`CompositorNodeHueSat`, `Gamma`, `ColorBalance` LGG & CDL, `Posterize`, `RGBToBW`, `Flip`).
"""
import json
import os
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXPECTED_HASH = "d13f752e3b9c"

BG = [
    [0.125, 0.25, 0.375, 1.0],
    [0.5, 0.75, 1.5, 0.75],
    [0.0625, 0.125, 0.0, 0.25],
    [0.0, 0.0, 0.0, 0.0],
    [0.25, 0.5, 0.75, 1.0],
    [1.5, 2.0, 0.125, 0.5],
    [0.125, 0.25, 0.375, 0.5],
    [0.5, 0.5, 0.5, 1.0],
    [0.8, 0.2, 0.4, 0.25],
    [0.3, 0.9, 0.1, 0.75],
    [0.05, 0.4, 0.6, 0.125],
    [0.9, 0.8, 0.2, 0.0],
    [0.375, 0.75, 0.2, 1.0],
    [0.75, 0.125, 0.25, 0.5],
    [0.125, 0.125, 0.0625, 0.5],
    [0.5, 0.625, 0.375, 1.0],
]

BODY = r"""
import bpy, json, pathlib
assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
D = pathlib.Path(__file__).parent
data = json.loads((D / "bg.json").read_text(encoding="utf-8"))
sc = bpy.context.scene
sc.render.engine = 'CYCLES'
sc.cycles.samples = 1
sc.cycles.device = 'CPU'
sc.cycles.use_adaptive_sampling = False
if hasattr(sc.render, 'compositor_device'):
    sc.render.compositor_device = 'CPU'
sc.render.resolution_x = sc.render.resolution_y = 4
sc.render.resolution_percentage = 100
sc.render.image_settings.file_format = 'OPEN_EXR'
sc.render.image_settings.color_mode = 'RGBA'
sc.render.image_settings.color_depth = '32'
sc.render.film_transparent = True
sc.view_settings.view_transform = 'Raw'
for obj in list(bpy.data.objects):
    bpy.data.objects.remove(obj, do_unlink=True)
bpy.ops.object.camera_add(location=(0, 0, 4))
sc.camera = bpy.context.object
tree = bpy.data.node_groups.new('W266Comp', 'CompositorNodeTree')
sc.compositing_node_group = tree
tree.interface.new_socket('Image', in_out='OUTPUT', socket_type='NodeSocketColor')

bg = bpy.data.images.new('BG', width=4, height=4, float_buffer=True, alpha=True)
bg.colorspace_settings.name = 'Non-Color'
bg.alpha_mode = 'CHANNEL_PACKED'
bg.pixels.foreach_set([x for row in data for x in row])
bg.update()

def run_case(label, build):
    tree.nodes.clear()
    src = tree.nodes.new('CompositorNodeImage')
    src.image = bg
    dst = tree.nodes.new('NodeGroupOutput')
    sock = build(tree, src.outputs['Image'])
    tree.links.new(sock, dst.inputs[0])
    p = D / (label + '.exr')
    sc.render.filepath = str(p)
    bpy.ops.render.render(write_still=True)
    im = bpy.data.images.load(str(p), check_existing=False)
    im.alpha_mode = 'CHANNEL_PACKED'
    pts = list(im.pixels)
    bpy.data.images.remove(im)
    return [pts[i:i+4] for i in range(0, len(pts), 4)]

def set_sock(node, ident, val):
    next(s for s in node.inputs if s.identifier == ident or s.name == ident).default_value = val

out = {}

def b_hs(t, s, h, sa, va, fa):
    n = t.nodes.new('CompositorNodeHueSat')
    t.links.new(s, n.inputs['Image'])
    set_sock(n, 'Hue', h); set_sock(n, 'Saturation', sa); set_sock(n, 'Value', va); set_sock(n, 'Fac', fa)
    return n.outputs['Image']
out['hue_sat_shift'] = run_case('hue_sat_shift', lambda t, s: b_hs(t, s, 0.625, 0.75, 1.25, 0.8))
out['hue_sat_identity'] = run_case('hue_sat_identity', lambda t, s: b_hs(t, s, 0.5, 1.0, 1.0, 1.0))

def b_gamma(t, s, g):
    n = t.nodes.new('ShaderNodeGamma')
    t.links.new(s, n.inputs['Color'])
    set_sock(n, 'Gamma', g)
    return n.outputs['Color']
out['gamma_22'] = run_case('gamma_22', lambda t, s: b_gamma(t, s, 2.2))
out['gamma_05'] = run_case('gamma_05', lambda t, s: b_gamma(t, s, 0.5))

def b_lgg(t, s):
    n = t.nodes.new('CompositorNodeColorBalance')
    set_sock(n, 'Type', 'Lift/Gamma/Gain')
    t.links.new(s, n.inputs['Image'])
    set_sock(n, 'Fac', 0.75)
    set_sock(n, 'Base Lift', 1.0); set_sock(n, 'Color Lift', (0.95, 1.0, 1.05, 1.0))
    set_sock(n, 'Base Gamma', 1.0); set_sock(n, 'Color Gamma', (1.1, 1.0, 0.9, 1.0))
    set_sock(n, 'Base Gain', 1.0); set_sock(n, 'Color Gain', (1.05, 0.95, 1.15, 1.0))
    return n.outputs['Image']
out['cb_lgg'] = run_case('cb_lgg', b_lgg)

def b_cdl(t, s):
    n = t.nodes.new('CompositorNodeColorBalance')
    set_sock(n, 'Type', 'Offset/Power/Slope (ASC-CDL)')
    t.links.new(s, n.inputs['Image'])
    set_sock(n, 'Fac', 0.85)
    # Use Base Offset (signed float) + non-negative Color Offset (Color socket clamps < 0).
    set_sock(n, 'Base Offset', -0.02); set_sock(n, 'Color Offset', (0.07, 0.0, 0.05, 1.0))
    set_sock(n, 'Base Power', 1.0); set_sock(n, 'Color Power', (1.1, 0.95, 1.2, 1.0))
    set_sock(n, 'Base Slope', 1.0); set_sock(n, 'Color Slope', (1.05, 0.9, 1.1, 1.0))
    return n.outputs['Image']
out['cb_cdl'] = run_case('cb_cdl', b_cdl)

def b_post(t, s):
    n = t.nodes.new('CompositorNodePosterize')
    t.links.new(s, n.inputs['Image'])
    set_sock(n, 'Steps', 5.0)
    return n.outputs['Image']
out['posterize_5'] = run_case('posterize_5', b_post)

def b_bw(t, s):
    n = t.nodes.new('CompositorNodeRGBToBW')
    t.links.new(s, n.inputs['Image'])
    return n.outputs['Val']
out['rgb_to_bw'] = run_case('rgb_to_bw', b_bw)

def b_flip(t, s):
    n = t.nodes.new('CompositorNodeFlip')
    t.links.new(s, n.inputs['Image'])
    if 'Flip X' in n.inputs:
        set_sock(n, 'Flip X', True); set_sock(n, 'Flip Y', True)
    else:
        n.axis = 'XY'
    return n.outputs['Image']
out['flip_xy'] = run_case('flip_xy', b_flip)

(D / "reference.json").write_text(json.dumps(out, allow_nan=False), encoding="utf-8")
"""

def main():
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w266_cmp_") as td:
        d = Path(td)
        (d / "bg.json").write_text(json.dumps(BG), encoding="utf-8")
        sc = d / "probe.py"
        sc.write_text(BODY, encoding="utf-8")
        subprocess.run(
            [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(sc)],
            env=dict(os.environ, TEMP=str(d), TMP=str(d)),
            cwd=ROOT, check=True,
        )
        ref = json.loads((d / "reference.json").read_text(encoding="utf-8"))

    env = dict(os.environ, CARGO_NET_OFFLINE="true", TMP=str(ROOT / "tests"), TEMP=str(ROOT / "tests"))
    if (ROOT / "target/cargo-home/registry").exists():
        env["CARGO_HOME"] = str(ROOT / "target/cargo-home")
    proc = subprocess.run(
        ["cargo", "run", "--offline", "--quiet", "-p", "aether_compositor", "--example", "wave266_compositor"],
        capture_output=True, text=True, encoding="utf-8", cwd=ROOT, env=env, check=True,
    )
    rust = json.loads(proc.stdout)

    cases = {}
    for k in ref:
        a, b = rust[k], ref[k]
        err = max(abs(x - y) for u, v in zip(a, b) for x, y in zip(u, v))
        tol = 2e-6
        ok = err <= tol
        row = {"pass": ok, "max_abs_error": err, "tolerance": tol}
        if not ok:
            row["rust_p0"] = a[0]
            row["blender_p0"] = b[0]
            row["rust_p8"] = a[8]
            row["blender_p8"] = b[8]
        cases[k] = row

    passed = sum(int(r["pass"]) for r in cases.values())
    failed = len(cases) - passed
    report = {
        "wave": 266,
        "blender": "5.2.2 LTS",
        "hash": EXPECTED_HASH,
        "passed": passed,
        "failed": failed,
        "cases": cases,
    }
    (ROOT / "mapping/wave266_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, r in cases.items() if not r["pass"]]
    print(f"wave266: {passed}/{len(cases)} PASS, {failed} FAIL {fails}")
    for k in fails:
        print(f"  FAIL {k}: err={cases[k]['max_abs_error']} rust0={cases[k]['rust_p0']} b0={cases[k]['blender_p0']}")
    raise SystemExit(0 if failed == 0 else 1)

if __name__ == "__main__":
    main()
