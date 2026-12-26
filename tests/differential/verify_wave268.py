"""Wave 268 differential parity verifier for Blender 5.2.2 LTS compositor lot 3:
`CompositorNodeColorCorrection` + all 8 `CompositorNodeFilter` kernels.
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
    [0.1, 0.2, 0.3, 1.0], [0.4, 0.5, 0.6, 0.75], [0.7, 0.8, 0.9, 0.5], [1.0, 0.25, 0.125, 1.0],
    [0.2, 0.9, 0.1, 0.5], [0.8, 0.1, 0.4, 1.0],  [0.05, 0.3, 0.7, 0.25],[0.6, 0.6, 0.6, 1.0],
    [0.0, 0.0, 0.0, 0.0], [0.3, 0.7, 0.5, 0.75], [0.9, 0.4, 0.2, 1.0], [0.15, 0.85, 0.35, 0.5],
    [0.5, 0.25, 0.75, 1.0],[0.25, 0.5, 0.1, 0.25],[0.75, 0.75, 0.2, 1.0],[0.125, 0.375, 0.625, 0.75],
]

BODY = r"""
import bpy, json, pathlib
assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
D = pathlib.Path(__file__).parent
data = json.loads((D / "bg.json").read_text(encoding="utf-8"))
sc = bpy.context.scene
sc.render.engine = 'CYCLES'; sc.cycles.samples = 1; sc.cycles.device = 'CPU'; sc.cycles.use_adaptive_sampling = False
if hasattr(sc.render, 'compositor_device'):
    sc.render.compositor_device = 'CPU'
sc.render.resolution_x = sc.render.resolution_y = 4; sc.render.resolution_percentage = 100
sc.render.image_settings.file_format = 'OPEN_EXR'; sc.render.image_settings.color_mode = 'RGBA'; sc.render.image_settings.color_depth = '32'
sc.render.film_transparent = True; sc.view_settings.view_transform = 'Raw'
for obj in list(bpy.data.objects):
    bpy.data.objects.remove(obj, do_unlink=True)
bpy.ops.object.camera_add(location=(0, 0, 4)); sc.camera = bpy.context.object
tree = bpy.data.node_groups.new('W268Comp', 'CompositorNodeTree'); sc.compositing_node_group = tree
tree.interface.new_socket('Image', in_out='OUTPUT', socket_type='NodeSocketColor')

bg = bpy.data.images.new('BG', width=4, height=4, float_buffer=True, alpha=True)
bg.colorspace_settings.name = 'Non-Color'; bg.alpha_mode = 'CHANNEL_PACKED'
bg.pixels.foreach_set([x for r in data for x in r]); bg.update()

def run_case(label, build):
    tree.nodes.clear()
    src = tree.nodes.new('CompositorNodeImage'); src.image = bg
    dst = tree.nodes.new('NodeGroupOutput')
    sock = build(tree, src.outputs['Image'])
    tree.links.new(sock, dst.inputs[0])
    p = D / (label + '.exr'); sc.render.filepath = str(p)
    bpy.ops.render.render(write_still=True)
    im = bpy.data.images.load(str(p), check_existing=False); im.alpha_mode = 'CHANNEL_PACKED'
    pts = list(im.pixels); bpy.data.images.remove(im)
    return [pts[i:i+4] for i in range(0, len(pts), 4)]

out = {}

def b_cc(t, s):
    n = t.nodes.new('CompositorNodeColorCorrection')
    t.links.new(s, n.inputs['Image'])
    vals = {
        'Mask': 0.85,
        'Master Saturation': 1.1, 'Master Contrast': 1.05, 'Master Gamma': 0.95, 'Master Gain': 1.02, 'Master Offset': 0.01,
        'Highlights Saturation': 0.9, 'Highlights Contrast': 1.1, 'Highlights Gamma': 1.05, 'Highlights Gain': 1.1, 'Highlights Offset': 0.02,
        'Midtones Saturation': 1.2, 'Midtones Contrast': 0.95, 'Midtones Gamma': 1.1, 'Midtones Gain': 0.95, 'Midtones Offset': -0.01,
        'Shadows Saturation': 0.8, 'Shadows Contrast': 1.0, 'Shadows Gamma': 0.9, 'Shadows Gain': 1.05, 'Shadows Offset': 0.03,
        'Midtones Start': 0.25, 'Midtones End': 0.65,
        'Apply On Red': True, 'Apply On Green': True, 'Apply On Blue': False,
    }
    for k, v in vals.items():
        next(sk for sk in n.inputs if sk.identifier == k).default_value = v
    return n.outputs['Image']
out['color_correction'] = run_case('color_correction', b_cc)

for key, mode, fac in [
    ('filter_soft', 'Soften', 0.8),
    ('filter_sharp_box', 'Box Sharpen', 0.6),
    ('filter_sharp_diamond', 'Diamond Sharpen', 0.7),
    ('filter_laplace', 'Laplace', 0.9),
    ('filter_sobel', 'Sobel', 1.0),
    ('filter_prewitt', 'Prewitt', 0.75),
    ('filter_kirsch', 'Kirsch', 0.5),
    ('filter_shadow', 'Shadow', 0.65),
]:
    def mk(m, f):
        def fn(t, s):
            n = t.nodes.new('CompositorNodeFilter')
            t.links.new(s, n.inputs['Image'])
            n.inputs['Fac'].default_value = f
            n.inputs['Type'].default_value = m
            return n.outputs['Image']
        return fn
    out[key] = run_case(key, mk(mode, fac))

(D / "reference.json").write_text(json.dumps(out, allow_nan=False), encoding="utf-8")
"""

def main():
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w268_cmp_") as td:
        d = Path(td)
        (d / "bg.json").write_text(json.dumps(BG), encoding="utf-8")
        sc = d / "probe.py"; sc.write_text(BODY, encoding="utf-8")
        subprocess.run(
            [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(sc)],
            env=dict(os.environ, TEMP=str(d), TMP=str(d)), cwd=ROOT, check=True,
        )
        ref = json.loads((d / "reference.json").read_text(encoding="utf-8"))

    env = dict(os.environ, CARGO_NET_OFFLINE="true", TMP=str(ROOT / "tests"), TEMP=str(ROOT / "tests"))
    if (ROOT / "target/cargo-home/registry").exists():
        env["CARGO_HOME"] = str(ROOT / "target/cargo-home")
    proc = subprocess.run(
        ["cargo", "run", "--offline", "--quiet", "-p", "aether_compositor", "--example", "wave268_compositor"],
        capture_output=True, text=True, encoding="utf-8", cwd=ROOT, env=env, check=True,
    )
    rust = json.loads(proc.stdout)

    cases = {}
    for k in ref:
        a, b = rust[k], ref[k]
        err = max(abs(x - y) for u, v in zip(a, b) for x, y in zip(u, v))
        tol = 3e-6
        ok = err <= tol
        row = {"pass": ok, "max_abs_error": err, "tolerance": tol}
        if not ok:
            row["rust_p5"] = a[5]
            row["blender_p5"] = b[5]
        cases[k] = row

    passed = sum(int(r["pass"]) for r in cases.values())
    failed = len(cases) - passed
    report = {"wave": 268, "blender": "5.2.2 LTS", "hash": EXPECTED_HASH, "passed": passed, "failed": failed, "cases": cases}
    (ROOT / "mapping/wave268_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, r in cases.items() if not r["pass"]]
    print(f"wave268: {passed}/{len(cases)} PASS, {failed} FAIL {fails}")
    for k in fails:
        print(f"  FAIL {k}: err={cases[k]['max_abs_error']} rust5={cases[k]['rust_p5']} b5={cases[k]['blender_p5']}")
    raise SystemExit(0 if failed == 0 else 1)

if __name__ == "__main__":
    main()
