"""Wave 271 Lot A differential parity verifier against Blender 5.2.2 LTS:
`Blur` (Flat/Tent/Quadratic/Cubic/Gauss/FastGauss [Direct/Deriche/VanVliet]),
`Convolve` (Float norm/unnorm, Color norm), `Bilateralblur`, `MaskToSDF`, `Zcombine` (non-AA).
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
FG = [
    [0.8, 0.1, 0.2, 0.5], [0.2, 0.7, 0.4, 1.0], [0.6, 0.3, 0.9, 0.25], [0.1, 0.9, 0.8, 0.75],
    [0.5, 0.5, 0.1, 0.0], [0.3, 0.2, 0.8, 0.6], [0.9, 0.8, 0.1, 0.9],  [0.4, 0.1, 0.5, 0.4],
    [0.7, 0.6, 0.3, 0.8], [0.15, 0.25, 0.95, 0.3], [0.25, 0.95, 0.45, 0.7], [0.85, 0.35, 0.65, 1.0],
    [0.05, 0.4, 0.9, 0.5], [0.65, 0.15, 0.35, 0.85], [0.35, 0.85, 0.75, 0.2], [0.95, 0.55, 0.15, 0.6],
]
KERN_F = [0.5, 1.0, 2.0, 0.0, 1.5, -0.5, 0.25, 0.75, 1.25]
KERN_C = [
    [0.2, 0.0, 0.5, 1.0], [0.4, 0.3, 0.1, 0.0], [0.1, 0.8, 0.2, 0.5],
    [0.0, 0.5, 0.9, 0.25], [1.0, 1.0, 1.0, 1.0], [0.3, 0.2, 0.4, 0.75],
    [0.6, 0.1, 0.0, 0.5], [0.5, 0.7, 0.3, 0.25], [0.25, 0.25, 0.75, 1.0],
]
MASK_BOOL = [
    1.0, 1.0, 1.0, 0.0,
    1.0, 1.0, 1.0, 0.0,
    1.0, 1.0, 0.0, 0.0,
    0.0, 0.0, 0.0, 0.0,
]
DEPTH_A = [1.0, 5.0, 2.0, 3.0, 4.0, 1.5, 6.0, 2.5, 3.5, 0.5, 7.0, 8.0, 2.0, 4.0, 1.0, 9.0]
DEPTH_B = [2.0, 4.0, 2.0, 1.0, 3.0, 2.5, 5.0, 3.5, 1.5, 1.0, 6.0, 8.0, 3.0, 2.0, 2.0, 5.0]

BODY = r"""
import bpy, json, pathlib
assert bpy.app.version == (5, 2, 2) and bpy.app.build_hash.decode() == "d13f752e3b9c"
D = pathlib.Path(__file__).parent
inp = json.loads((D / "inputs.json").read_text(encoding="utf-8"))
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
tree = bpy.data.node_groups.new('W271AComp', 'CompositorNodeTree'); sc.compositing_node_group = tree
tree.interface.new_socket('Image', in_out='OUTPUT', socket_type='NodeSocketColor')

def make_img(name, w, h, rows):
    im = bpy.data.images.new(name, width=w, height=h, float_buffer=True, alpha=True)
    im.colorspace_settings.name = 'Non-Color'; im.alpha_mode = 'CHANNEL_PACKED'
    im.pixels.foreach_set([x for r in rows for x in r]); im.update()
    return im

bg = make_img('BG', 4, 4, inp['bg'])
fg = make_img('FG', 4, 4, inp['fg'])
kf = make_img('KF', 3, 3, [[v, v, v, 1.0] for v in inp['kern_f']])
kc = make_img('KC', 3, 3, inp['kern_c'])
mk = make_img('MK', 4, 4, [[v, v, v, 1.0] for v in inp['mask']])
za = make_img('ZA', 4, 4, [[v, v, v, 1.0] for v in inp['depth_a']])
zb = make_img('ZB', 4, 4, [[v, v, v, 1.0] for v in inp['depth_b']])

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

def b_blur(t, sx, sy, btype, sep):
    n = t.nodes.new('CompositorNodeBlur')
    t.links.new(img_node(t, bg), n.inputs['Image'])
    n.inputs['Size'].default_value = (sx, sy)
    n.inputs['Type'].default_value = btype
    n.inputs['Extend Bounds'].default_value = False
    n.inputs['Separable'].default_value = sep
    return n.outputs['Image']

out['blur_flat_sep'] = run_case('blur_flat_sep', lambda t: b_blur(t, 1.5, 2.0, 'Flat', True))
out['blur_flat_2d'] = run_case('blur_flat_2d', lambda t: b_blur(t, 1.5, 2.0, 'Flat', False))
out['blur_tent_sep'] = run_case('blur_tent_sep', lambda t: b_blur(t, 2.0, 1.5, 'Tent', True))
out['blur_tent_2d'] = run_case('blur_tent_2d', lambda t: b_blur(t, 2.0, 1.5, 'Tent', False))
out['blur_quad_2d'] = run_case('blur_quad_2d', lambda t: b_blur(t, 2.0, 2.0, 'Quadratic', False))
out['blur_cubic_sep'] = run_case('blur_cubic_sep', lambda t: b_blur(t, 2.0, 1.5, 'Cubic', True))
out['blur_gauss'] = run_case('blur_gauss', lambda t: b_blur(t, 2.0, 3.0, 'Gaussian', True))
out['blur_fast_gauss_small'] = run_case('blur_fast_gauss_small', lambda t: b_blur(t, 2.0, 3.0, 'Fast Gaussian', True))
out['blur_fast_gauss_deriche'] = run_case('blur_fast_gauss_deriche', lambda t: b_blur(t, 12.0, 9.0, 'Fast Gaussian', True))
out['blur_fast_gauss_van_vliet'] = run_case('blur_fast_gauss_van_vliet', lambda t: b_blur(t, 99.0, 102.0, 'Fast Gaussian', True))

def b_conv_f(t, norm):
    n = t.nodes.new('CompositorNodeConvolve')
    t.links.new(img_node(t, bg), n.inputs['Image'])
    n.inputs['Kernel Data Type'].default_value = 'Float'
    t.links.new(img_node(t, kf), n.inputs['Float Kernel'])
    n.inputs['Normalize Kernel'].default_value = norm
    return n.outputs['Image']
out['convolve_float_norm'] = run_case('convolve_float_norm', lambda t: b_conv_f(t, True))
out['convolve_float_unnorm'] = run_case('convolve_float_unnorm', lambda t: b_conv_f(t, False))

def b_conv_c(t, norm):
    n = t.nodes.new('CompositorNodeConvolve')
    t.links.new(img_node(t, bg), n.inputs['Image'])
    n.inputs['Kernel Data Type'].default_value = 'Color'
    t.links.new(img_node(t, kc), n.inputs['Color Kernel'])
    n.inputs['Normalize Kernel'].default_value = norm
    return n.outputs['Image']
out['convolve_color_norm'] = run_case('convolve_color_norm', lambda t: b_conv_c(t, True))

def b_bilat(t):
    n = t.nodes.new('CompositorNodeBilateralblur')
    t.links.new(img_node(t, bg), n.inputs['Image'])
    t.links.new(img_node(t, fg), n.inputs['Determinator'])
    n.inputs['Size'].default_value = 1
    n.inputs['Threshold'].default_value = 0.35
    return n.outputs['Image']
out['bilateral_blur'] = run_case('bilateral_blur', b_bilat)

def b_sdf(t):
    n = t.nodes.new('CompositorNodeMaskToSDF')
    t.links.new(img_node(t, mk), n.inputs['Mask'])
    return n.outputs['SDF']
out['mask_to_sdf'] = run_case('mask_to_sdf', b_sdf)

def b_zcomb(t, use_alpha, out_name):
    n = t.nodes.new('CompositorNodeZcombine')
    t.links.new(img_node(t, bg), n.inputs['A'])
    t.links.new(img_node(t, za), n.inputs['Depth A'])
    t.links.new(img_node(t, fg), n.inputs['B'])
    t.links.new(img_node(t, zb), n.inputs['Depth B'])
    n.inputs['Use Alpha'].default_value = use_alpha
    n.inputs['Anti-Alias'].default_value = False
    return n.outputs[out_name]
out['z_combine_no_alpha'] = run_case('z_combine_no_alpha', lambda t: b_zcomb(t, False, 'Result'))
out['z_combine_use_alpha'] = run_case('z_combine_use_alpha', lambda t: b_zcomb(t, True, 'Result'))
out['z_combine_depth'] = run_case('z_combine_depth', lambda t: b_zcomb(t, False, 'Depth'))

(D / "reference.json").write_text(json.dumps(out, allow_nan=False), encoding="utf-8")
"""

def main():
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w271_a_cmp_") as td:
        d = Path(td)
        (d / "inputs.json").write_text(json.dumps({
            "bg": BG, "fg": FG, "kern_f": KERN_F, "kern_c": KERN_C,
            "mask": MASK_BOOL, "depth_a": DEPTH_A, "depth_b": DEPTH_B,
        }), encoding="utf-8")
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
         "-p", "aether_compositor", "--example", "w271_a_compositor"],
        capture_output=True, text=True, encoding="utf-8", cwd=ROOT, env=env, check=True,
    )
    rust = json.loads(proc.stdout)

    cases = {}
    scalar_rgb_only = {"mask_to_sdf", "z_combine_depth"}
    for k in ref:
        a, b = rust[k], ref[k]
        # Scalar outputs (Float -> EXR RGB + A=1.0).
        cols = 3 if k in scalar_rgb_only else 4
        err = max(abs(x - y) for u, v in zip(a, b) for x, y in zip(u[:cols], v[:cols]))
        tol = 3e-6
        ok = err <= tol
        row = {"pass": ok, "max_abs_error": err, "tolerance": tol}
        if not ok:
            worst_i = max(range(len(a)), key=lambda i: max(abs(a[i][c] - b[i][c]) for c in range(cols)))
            row["worst_px"] = worst_i
            row["rust_px"] = a[worst_i]
            row["blender_px"] = b[worst_i]
        cases[k] = row

    passed = sum(int(r["pass"]) for r in cases.values())
    failed = len(cases) - passed
    report = {"wave": "271_a", "blender": "5.2.2 LTS", "hash": EXPECTED_HASH, "passed": passed, "failed": failed, "cases": cases}
    (ROOT / "mapping/w271_a_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, r in cases.items() if not r["pass"]]
    print(f"w271_a: {passed}/{len(cases)} PASS, {failed} FAIL {fails}")
    for k in fails:
        r = cases[k]
        print(f"  FAIL {k}: err={r['max_abs_error']} px={r['worst_px']} rust={r['rust_px']} blender={r['blender_px']}")
    raise SystemExit(0 if failed == 0 else 1)

if __name__ == "__main__":
    main()
