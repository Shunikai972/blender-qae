"""Wave 269 differential parity verifier for Blender 5.2.2 LTS compositor lot 4:
`Despeckle`, `AlphaCrop`, `DilateErode` (Step +1/-1), `Translate` (Clip/Repeat/Extend), `Normal`.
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
    [0.2, 0.9, 0.1, 0.5], [0.95, 0.1, 0.9, 1.0], [0.05, 0.3, 0.7, 0.25],[0.6, 0.6, 0.6, 1.0],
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
tree = bpy.data.node_groups.new('W269Comp', 'CompositorNodeTree'); sc.compositing_node_group = tree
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

def b_desp(t, s):
    n = t.nodes.new('CompositorNodeDespeckle')
    t.links.new(s, n.inputs['Image'])
    n.inputs['Fac'].default_value = 0.75
    n.inputs['Color Threshold'].default_value = 0.2
    n.inputs['Neighbor Threshold'].default_value = 0.3
    return n.outputs['Image']
out['despeckle'] = run_case('despeckle', b_desp)

def b_crop(t, s):
    n = t.nodes.new('CompositorNodeCrop')
    t.links.new(s, n.inputs['Image'])
    n.inputs['X'].default_value = 1; n.inputs['Y'].default_value = 1
    n.inputs['Width'].default_value = 2; n.inputs['Height'].default_value = 2
    n.inputs['Alpha Crop'].default_value = True
    return n.outputs['Image']
out['alpha_crop'] = run_case('alpha_crop', b_crop)

def b_de(t, s, sz):
    n = t.nodes.new('CompositorNodeDilateErode')
    t.links.new(s, n.inputs['Mask'])
    n.inputs['Type'].default_value = 'Steps'
    n.inputs['Size'].default_value = sz
    return n.outputs['Mask']
out['dilate_1'] = run_case('dilate_1', lambda t, s: b_de(t, s, 1))
out['erode_1'] = run_case('erode_1', lambda t, s: b_de(t, s, -1))

def b_tr(t, s, dx, dy, mode):
    n = t.nodes.new('CompositorNodeTranslate')
    t.links.new(s, n.inputs['Image'])
    n.inputs['X'].default_value = float(dx); n.inputs['Y'].default_value = float(dy)
    n.inputs['Interpolation'].default_value = 'Nearest'
    n.inputs['Extension X'].default_value = mode
    n.inputs['Extension Y'].default_value = mode
    return n.outputs['Image']
out['translate_clip'] = run_case('translate_clip', lambda t, s: b_tr(t, s, 1, -1, 'Clip'))
out['translate_repeat'] = run_case('translate_repeat', lambda t, s: b_tr(t, s, 1, 2, 'Repeat'))
out['translate_extend'] = run_case('translate_extend', lambda t, s: b_tr(t, s, -1, 1, 'Extend'))

def b_norm(t, s):
    n = t.nodes.new('CompositorNodeNormal')
    n.outputs['Normal'].default_value = (3.0, -4.0, 12.0)
    return n.outputs['Normal']
out['normal_const'] = run_case('normal_const', b_norm)

(D / "reference.json").write_text(json.dumps(out, allow_nan=False), encoding="utf-8")
"""

def main():
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w269_cmp_") as td:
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
        ["cargo", "run", "--offline", "--quiet", "-p", "aether_compositor", "--example", "wave269_compositor"],
        capture_output=True, text=True, encoding="utf-8", cwd=ROOT, env=env, check=True,
    )
    rust = json.loads(proc.stdout)

    cases = {}
    for k in ref:
        a, b = rust[k], ref[k]
        # Normal node in Blender outputs RGB + alpha 1.0 (compare RGB if EXR converts 3-vec).
        err = max(abs(x - y) for u, v in zip(a, b) for x, y in zip(u[:3] if k == "normal_const" else u, v[:3] if k == "normal_const" else v))
        tol = 3e-6
        ok = err <= tol
        row = {"pass": ok, "max_abs_error": err, "tolerance": tol}
        if not ok:
            row["rust_p5"] = a[5]
            row["blender_p5"] = b[5]
        cases[k] = row

    passed = sum(int(r["pass"]) for r in cases.values())
    failed = len(cases) - passed
    report = {"wave": 269, "blender": "5.2.2 LTS", "hash": EXPECTED_HASH, "passed": passed, "failed": failed, "cases": cases}
    (ROOT / "mapping/wave269_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, r in cases.items() if not r["pass"]]
    print(f"wave269: {passed}/{len(cases)} PASS, {failed} FAIL {fails}")
    for k in fails:
        print(f"  FAIL {k}: err={cases[k]['max_abs_error']} rust5={cases[k]['rust_p5']} b5={cases[k]['blender_p5']}")
    raise SystemExit(0 if failed == 0 else 1)

if __name__ == "__main__":
    main()
