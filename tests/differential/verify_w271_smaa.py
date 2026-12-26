"""Wave 271 SMAA differential parity verifier against Blender 5.2.2 LTS:
`CompositorNodeAntiAliasing` (default / sharp corners / round corners) +
`CompositorNodeZcombine` (`Anti-Alias = True`, with & without `Use Alpha`, plus `Depth`).
"""
import json
import os
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = Path(r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe")
EXPECTED_HASH = "d13f752e3b9c"

W = H = 16
IMG = []
B_IMG = []
ZA = []
ZB = []
for y in range(H):
    for x in range(W):
        if (x * 3 > y * 2 + 4) or (2 <= x <= 5 and 10 <= y <= 14):
            IMG.append([0.95, 0.85, 0.35, 1.0])
            ZA.append(1.0)
        else:
            IMG.append([0.05, 0.08, 0.12, 1.0])
            ZA.append(5.0)
        B_IMG.append([0.2, 0.3, 0.9, 0.8] if (x + y) % 5 == 0 else [0.1, 0.7, 0.2, 0.6])
        ZB.append(3.0)

BODY = r"""
import bpy, json, pathlib
assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
D = pathlib.Path(__file__).parent
inp = json.loads((D / "inputs.json").read_text(encoding="utf-8"))
sc = bpy.context.scene
sc.render.engine = 'CYCLES'; sc.cycles.samples = 1; sc.cycles.device = 'CPU'; sc.cycles.use_adaptive_sampling = False
if hasattr(sc.render, 'compositor_device'):
    sc.render.compositor_device = 'CPU'
sc.render.resolution_x = sc.render.resolution_y = 16; sc.render.resolution_percentage = 100
sc.render.image_settings.file_format = 'OPEN_EXR'; sc.render.image_settings.color_mode = 'RGBA'; sc.render.image_settings.color_depth = '32'
sc.render.film_transparent = True; sc.view_settings.view_transform = 'Raw'
for obj in list(bpy.data.objects):
    bpy.data.objects.remove(obj, do_unlink=True)
bpy.ops.object.camera_add(location=(0, 0, 4)); sc.camera = bpy.context.object
tree = bpy.data.node_groups.new('W271SMAA', 'CompositorNodeTree'); sc.compositing_node_group = tree
tree.interface.new_socket('Image', in_out='OUTPUT', socket_type='NodeSocketColor')

def make_img(name, rows):
    im = bpy.data.images.new(name, width=16, height=16, float_buffer=True, alpha=True)
    im.colorspace_settings.name = 'Non-Color'; im.alpha_mode = 'CHANNEL_PACKED'
    im.pixels.foreach_set([x for r in rows for x in r]); im.update()
    return im

im_a = make_img('A', inp['img'])
im_b = make_img('B', inp['b'])
im_za = make_img('ZA', [[v, v, v, 1.0] for v in inp['za']])
im_zb = make_img('ZB', [[v, v, v, 1.0] for v in inp['zb']])

def run_case(label, build):
    tree.nodes.clear()
    dst = tree.nodes.new('NodeGroupOutput')
    sock = build(tree)
    tree.links.new(sock, dst.inputs[0])
    p = D / (label + '.exr'); sc.render.filepath = str(p)
    bpy.ops.render.render(write_still=True)
    im = bpy.data.images.load(str(p), check_existing=False); im.alpha_mode = 'CHANNEL_PACKED'
    pts = list(im.pixels); bpy.data.images.remove(im)
    return [pts[i:i+4] for i in range(0, len(pts), 4)]

def img_node(t, im):
    n = t.nodes.new('CompositorNodeImage'); n.image = im
    return n.outputs['Image']

out = {}

def b_aa(t, thr, cl, cr):
    n = t.nodes.new('CompositorNodeAntiAliasing')
    t.links.new(img_node(t, im_a), n.inputs['Image'])
    n.inputs['Threshold'].default_value = thr
    n.inputs['Contrast Limit'].default_value = cl
    n.inputs['Corner Rounding'].default_value = cr
    return n.outputs['Image']

out['aa_default'] = run_case('aa_default', lambda t: b_aa(t, 0.2, 2.0, 0.25))
out['aa_sharp_corners'] = run_case('aa_sharp_corners', lambda t: b_aa(t, 0.1, 1.5, 0.0))
out['aa_round_corners'] = run_case('aa_round_corners', lambda t: b_aa(t, 0.1, 2.5, 1.0))

def b_zcomb(t, use_alpha, out_name):
    n = t.nodes.new('CompositorNodeZcombine')
    t.links.new(img_node(t, im_a), n.inputs['A'])
    t.links.new(img_node(t, im_za), n.inputs['Depth A'])
    t.links.new(img_node(t, im_b), n.inputs['B'])
    t.links.new(img_node(t, im_zb), n.inputs['Depth B'])
    n.inputs['Use Alpha'].default_value = use_alpha
    n.inputs['Anti-Alias'].default_value = True
    return n.outputs[out_name]

out['z_combine_aa_no_alpha'] = run_case('z_combine_aa_no_alpha', lambda t: b_zcomb(t, False, 'Result'))
out['z_combine_aa_use_alpha'] = run_case('z_combine_aa_use_alpha', lambda t: b_zcomb(t, True, 'Result'))
out['z_combine_aa_depth'] = run_case('z_combine_aa_depth', lambda t: b_zcomb(t, False, 'Depth'))

(D / "reference.json").write_text(json.dumps(out, allow_nan=False), encoding="utf-8")
"""

def main():
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w271_smaa_cmp_") as td:
        d = Path(td)
        (d / "inputs.json").write_text(json.dumps({"img": IMG, "b": B_IMG, "za": ZA, "zb": ZB}), encoding="utf-8")
        sc = d / "probe.py"
        sc.write_text(BODY, encoding="utf-8")
        subprocess.run(
            [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(sc)],
            env=dict(os.environ, TEMP=str(d), TMP=str(d)), cwd=ROOT, check=True,
        )
        ref = json.loads((d / "reference.json").read_text(encoding="utf-8"))

    env = dict(os.environ, CARGO_NET_OFFLINE="true", TMP=str(ROOT / "tests"), TEMP=str(ROOT / "tests"))
    if (ROOT / "target/cargo-home/registry").exists():
        env["CARGO_HOME"] = str(ROOT / "target/cargo-home")
    proc = subprocess.run(
        ["cargo", "run", "--offline", "--target-dir", "target/sub_comp", "--quiet",
         "-p", "aether_compositor", "--example", "w271_smaa_compositor"],
        capture_output=True, text=True, encoding="utf-8", cwd=ROOT, env=env, check=True,
    )
    rust = json.loads(proc.stdout)

    cases = {}
    for k in ref:
        a, b = rust[k], ref[k]
        cols = 3 if k == "z_combine_aa_depth" else 4
        err = max(abs(x - y) for u, v in zip(a, b) for x, y in zip(u[:cols], v[:cols]))
        tol = 3e-6
        ok = err <= tol
        row = {"pass": ok, "max_abs_error": err, "tolerance": tol}
        if not ok:
            worst_i = max(range(len(a)), key=lambda i: max(abs(a[i][c] - b[i][c]) for c in range(cols)))
            row["worst_px"] = worst_i
            row["worst_xy"] = [worst_i % W, worst_i // W]
            row["rust_px"] = a[worst_i]
            row["blender_px"] = b[worst_i]
        cases[k] = row

    passed = sum(int(r["pass"]) for r in cases.values())
    failed = len(cases) - passed
    report = {"wave": "271_smaa", "blender": "5.2.2 LTS", "hash": EXPECTED_HASH, "passed": passed, "failed": failed, "cases": cases}
    (ROOT / "mapping/w271_smaa_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, r in cases.items() if not r["pass"]]
    print(f"w271_smaa: {passed}/{len(cases)} PASS, {failed} FAIL {fails}")
    for k in fails:
        r = cases[k]
        print(f"  FAIL {k}: err={r['max_abs_error']} xy={r['worst_xy']} rust={r['rust_px']} blender={r['blender_px']}")
    raise SystemExit(0 if failed == 0 else 1)

if __name__ == "__main__":
    main()
