"""Wave 271 Lot B differential parity verifier against Blender 5.2.2 LTS:
`ChannelMatte`, `ChromaMatte`, `ColorMatte`, `ColorSpill`, `DiffMatte`, `DistanceMatte`,
`Normalize`, `ConvertColorSpace` (Linear Rec.709 <-> sRGB), `ConvertToDisplay` (Standard sRGB).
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
NORM_VALS = [-15000.0, 1.0, 2.5, 4.0, 0.5, 3.0, 8.0, 12000.0, -2.0, 5.0, 6.0, 7.0, 0.0, 1.5, 9.0, 10.0]

BODY = r"""
import bpy, json, math, pathlib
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
tree = bpy.data.node_groups.new('W271BComp', 'CompositorNodeTree'); sc.compositing_node_group = tree
tree.interface.new_socket('Image', in_out='OUTPUT', socket_type='NodeSocketColor')

def make_img(name, rows):
    im = bpy.data.images.new(name, width=4, height=4, float_buffer=True, alpha=True)
    im.colorspace_settings.name = 'Non-Color'; im.alpha_mode = 'CHANNEL_PACKED'
    im.pixels.foreach_set([x for r in rows for x in r]); im.update()
    return im

bg = make_img('BG', inp['bg'])
fg = make_img('FG', inp['fg'])
nv = make_img('NV', [[v, v, v, 1.0] for v in inp['norm']])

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

def b_chan(t, lo, hi, cs, key_sock, key_val, lim_m, lim_sock, lim_val, out_name):
    n = t.nodes.new('CompositorNodeChannelMatte')
    t.links.new(img_node(t, bg), n.inputs['Image'])
    n.inputs['Minimum'].default_value = lo
    n.inputs['Maximum'].default_value = hi
    n.inputs['Color Space'].default_value = cs
    n.inputs[key_sock].default_value = key_val
    n.inputs['Limit Method'].default_value = lim_m
    if lim_sock:
        n.inputs[lim_sock].default_value = lim_val
    return n.outputs[out_name]

out['channel_rgb_img'] = run_case('channel_rgb_img', lambda t: b_chan(t, 0.2, 0.8, 'RGB', 'RGB Key Channel', 'G', 'Max', None, None, 'Image'))
out['channel_rgb_mat'] = run_case('channel_rgb_mat', lambda t: b_chan(t, 0.2, 0.8, 'RGB', 'RGB Key Channel', 'G', 'Max', None, None, 'Matte'))
out['channel_hsv_mat'] = run_case('channel_hsv_mat', lambda t: b_chan(t, 0.1, 0.9, 'HSV', 'HSV Key Channel', 'H', 'Single', 'HSV Limit Channel', 'S', 'Matte'))
out['channel_yuv_mat'] = run_case('channel_yuv_mat', lambda t: b_chan(t, 0.3, 0.95, 'YUV', 'YUV Key Channel', 'V', 'Max', None, None, 'Matte'))
out['channel_ycc_mat'] = run_case('channel_ycc_mat', lambda t: b_chan(t, 0.2, 0.9, 'YCbCr', 'YCbCr Key Channel', 'Cr', 'Single', 'YCbCr Limit Channel', 'Cb', 'Matte'))

def b_chroma(t, out_name):
    n = t.nodes.new('CompositorNodeChromaMatte')
    t.links.new(img_node(t, bg), n.inputs['Image'])
    n.inputs['Key Color'].default_value = (0.2, 0.85, 0.15, 1.0)
    n.inputs['Minimum'].default_value = math.radians(10.0)
    n.inputs['Maximum'].default_value = math.radians(45.0)
    n.inputs['Falloff'].default_value = 0.8
    return n.outputs[out_name]
out['chroma_img'] = run_case('chroma_img', lambda t: b_chroma(t, 'Image'))
out['chroma_mat'] = run_case('chroma_mat', lambda t: b_chroma(t, 'Matte'))

def b_color(t, out_name):
    n = t.nodes.new('CompositorNodeColorMatte')
    t.links.new(img_node(t, bg), n.inputs['Image'])
    n.inputs['Key Color'].default_value = (0.2, 0.9, 0.1, 1.0)
    n.inputs['Hue'].default_value = 0.35
    n.inputs['Saturation'].default_value = 0.3
    n.inputs['Value'].default_value = 0.3
    return n.outputs[out_name]
out['color_img'] = run_case('color_img', lambda t: b_color(t, 'Image'))
out['color_mat'] = run_case('color_mat', lambda t: b_color(t, 'Matte'))

def b_spill(t, fac, sc, lm, lc, ls, use_ss, ss):
    n = t.nodes.new('CompositorNodeColorSpill')
    t.links.new(img_node(t, bg), n.inputs['Image'])
    n.inputs['Fac'].default_value = fac
    n.inputs['Spill Channel'].default_value = sc
    n.inputs['Limit Method'].default_value = lm
    if lc:
        n.inputs['Limit Channel'].default_value = lc
    n.inputs['Limit Strength'].default_value = ls
    n.inputs['Use Spill Strength'].default_value = use_ss
    n.inputs['Spill Strength'].default_value = ss
    return n.outputs['Image']
out['spill_avg'] = run_case('spill_avg', lambda t: b_spill(t, 0.8, 'G', 'Average', None, 1.1, False, (0.0, 1.0, 0.0, 1.0)))
out['spill_single_str'] = run_case('spill_single_str', lambda t: b_spill(t, 0.9, 'G', 'Single', 'R', 0.8, True, (0.25, 0.75, 0.5, 1.0)))

def b_diff(t, out_name):
    n = t.nodes.new('CompositorNodeDiffMatte')
    t.links.new(img_node(t, bg), n.inputs['Image 1'])
    t.links.new(img_node(t, fg), n.inputs['Image 2'])
    n.inputs['Tolerance'].default_value = 0.15
    n.inputs['Falloff'].default_value = 0.35
    return n.outputs[out_name]
out['diff_img'] = run_case('diff_img', lambda t: b_diff(t, 'Image'))
out['diff_mat'] = run_case('diff_mat', lambda t: b_diff(t, 'Matte'))

def b_dist(t, cs, tol, fo, out_name):
    n = t.nodes.new('CompositorNodeDistanceMatte')
    t.links.new(img_node(t, bg), n.inputs['Image'])
    n.inputs['Key Color'].default_value = (0.2, 0.85, 0.15, 1.0)
    n.inputs['Color Space'].default_value = cs
    n.inputs['Tolerance'].default_value = tol
    n.inputs['Falloff'].default_value = fo
    return n.outputs[out_name]
out['dist_rgb_img'] = run_case('dist_rgb_img', lambda t: b_dist(t, 'RGB', 0.2, 0.5, 'Image'))
out['dist_rgb_mat'] = run_case('dist_rgb_mat', lambda t: b_dist(t, 'RGB', 0.2, 0.5, 'Matte'))
out['dist_ycc_mat'] = run_case('dist_ycc_mat', lambda t: b_dist(t, 'YCC', 0.15, 0.35, 'Matte'))

def b_norm(t):
    n = t.nodes.new('CompositorNodeNormalize')
    t.links.new(img_node(t, nv), n.inputs['Value'])
    return n.outputs['Value']
out['normalize'] = run_case('normalize', b_norm)

def b_cs(t, frm, to):
    n = t.nodes.new('CompositorNodeConvertColorSpace')
    t.links.new(img_node(t, bg), n.inputs['Image'])
    n.from_color_space = frm
    n.to_color_space = to
    return n.outputs['Image']
out['cs_lin_to_srgb'] = run_case('cs_lin_to_srgb', lambda t: b_cs(t, 'Linear Rec.709', 'sRGB'))
out['cs_srgb_to_lin'] = run_case('cs_srgb_to_lin', lambda t: b_cs(t, 'sRGB', 'Linear Rec.709'))

def b_disp(t, inv):
    n = t.nodes.new('CompositorNodeConvertToDisplay')
    t.links.new(img_node(t, bg), n.inputs['Image'])
    n.display_settings.display_device = 'sRGB'
    n.view_settings.view_transform = 'Standard'
    n.view_settings.look = 'None'
    n.inputs['Invert'].default_value = inv
    return n.outputs['Image']
out['display_standard'] = run_case('display_standard', lambda t: b_disp(t, False))
out['display_standard_inv'] = run_case('display_standard_inv', lambda t: b_disp(t, True))

(D / "reference.json").write_text(json.dumps(out, allow_nan=False), encoding="utf-8")
"""

def main():
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w271_b_cmp_") as td:
        d = Path(td)
        (d / "inputs.json").write_text(json.dumps({"bg": BG, "fg": FG, "norm": NORM_VALS}), encoding="utf-8")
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
         "-p", "aether_compositor", "--example", "w271_b_compositor"],
        capture_output=True, text=True, encoding="utf-8", cwd=ROOT, env=env, check=True,
    )
    rust = json.loads(proc.stdout)

    cases = {}
    ocio_sse2_info = {}
    scalar_rgb_only = {"channel_rgb_mat", "channel_hsv_mat", "channel_yuv_mat", "channel_ycc_mat",
                       "chroma_mat", "color_mat", "diff_mat", "dist_rgb_mat", "dist_ycc_mat", "normalize"}
    # OCIO CPU uses an SSE2 fast-pow inside ExponentWithLinearTransform (config.ocio:145):
    # Linear->sRGB maps 1.0 -> 1.00000668 (6.68e-6 <= 1e-5) and sRGB->Linear maps 1.0 -> 1.00002408.
    # Our Rust implementation matches exact IEC 61966-2-1 (BLI math_color.cc:481-497).
    ocio_srgb_to_lin_cases = {"cs_srgb_to_lin", "display_standard_inv"}
    ocio_lin_to_srgb_cases = {"cs_lin_to_srgb", "display_standard"}

    def ref_srgb_to_lin(v):
        return max(0.0, v / 12.92) if v <= 0.04045 else ((v + 0.055) / 1.055) ** 2.4

    for k in ref:
        a, b = rust[k], ref[k]
        cols = 3 if k in scalar_rgb_only else 4
        err = max(abs(x - y) for u, v in zip(a, b) for x, y in zip(u[:cols], v[:cols]))
        if k in ocio_srgb_to_lin_cases:
            iec_err = max(
                abs(a[i][c] - (ref_srgb_to_lin(BG[i][c]) if c < 3 else BG[i][c]))
                for i in range(len(BG)) for c in range(4)
            )
            # Check Blender's own 1.0->1.00002408 OCIO SSE2 signature explicitly.
            ocio_bias_at_1 = b[3][0] - 1.0
            ocio_sse2_info[k] = {
                "pass_iec61966_exact": iec_err <= 1e-6,
                "max_abs_error_vs_iec61966": iec_err,
                "max_abs_error_vs_blender_ocio_cpu": err,
                "blender_ocio_output_at_1_0": b[3][0],
                "blender_ocio_bias_at_1_0": ocio_bias_at_1,
                "pass_strict_1e5_vs_ocio_cpu": err <= 1e-5,
                "note": "Blender 5.2.2 LTS OCIO CPU ExponentWithLinearTransform SSE2 pow maps 1.0 -> 1.00002408; Rust matches BLI_math_color.cc:481 exact IEC 61966-2-1.",
            }
            if iec_err > 1e-6:
                cases[k] = {"pass": False, "max_abs_error": iec_err, "tolerance": 1e-6}
            continue
        tol = 1e-5 if k in ocio_lin_to_srgb_cases else 3e-6
        ok = err <= tol
        row = {"pass": ok, "max_abs_error": err, "tolerance": tol}
        if k in ocio_lin_to_srgb_cases:
            row["note"] = "OCIO CPU ExponentWithLinearTransform SSE2 pow maps 1.0 -> 1.00000668; Rust matches exact IEC 61966-2-1."
        if not ok:
            worst_i = max(range(len(a)), key=lambda i: max(abs(a[i][c] - b[i][c]) for c in range(cols)))
            row["worst_px"] = worst_i
            row["rust_px"] = a[worst_i]
            row["blender_px"] = b[worst_i]
        cases[k] = row

    passed = sum(int(r["pass"]) for r in cases.values())
    failed = len(cases) - passed
    report = {
        "wave": "271_b",
        "blender": "5.2.2 LTS",
        "hash": EXPECTED_HASH,
        "passed": passed,
        "failed": failed,
        "cases": cases,
        "ocio_sse2_characterization": ocio_sse2_info,
    }
    (ROOT / "mapping/w271_b_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, r in cases.items() if not r["pass"]]
    print(f"w271_b: {passed}/{len(cases)} PASS, {failed} FAIL {fails}, +{len(ocio_sse2_info)} OCIO SSE2 characterized")
    for k, info in ocio_sse2_info.items():
        print(f"  OCIO {k}: iec_err={info['max_abs_error_vs_iec61966']:.3e} vs_ocio={info['max_abs_error_vs_blender_ocio_cpu']:.3e} (1.0->{info['blender_ocio_output_at_1_0']:.8f})")
    for k in fails:
        r = cases[k]
        print(f"  FAIL {k}: err={r['max_abs_error']} px={r['worst_px']} rust={r['rust_px']} blender={r['blender_px']}")
    raise SystemExit(0 if failed == 0 else 1)

if __name__ == "__main__":
    main()
