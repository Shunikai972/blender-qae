"""Wave 271 Lot C differential parity verifier against Blender 5.2.2 LTS:
`Kuwahara` (Classic/Anisotropic), `BokehImage` (full 512x512), `BokehBlur`,
`Lensdist` (Horizontal/Radial/Fit), `Scale`/`Rotate`/`Transform` (Nearest/Bilinear),
`Tonemap` (RH_SIMPLE/RD_PHOTORECEPTOR), `MapUV`, `DoubleEdgeMask`.
"""
import array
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
BOKEH_SMALL = [
    [0.0, 0.1, 0.2, 1.0], [0.5, 0.3, 0.1, 1.0], [0.8, 0.9, 0.4, 1.0], [0.2, 0.0, 0.6, 1.0],
    [0.4, 0.7, 0.3, 1.0], [1.0, 0.8, 0.9, 1.0], [0.6, 0.5, 0.7, 1.0], [0.1, 0.2, 0.8, 1.0],
    [0.3, 0.4, 0.5, 1.0], [0.9, 0.2, 0.3, 1.0], [0.7, 0.6, 0.2, 1.0], [0.0, 0.9, 0.1, 1.0],
    [0.2, 0.5, 0.8, 1.0], [0.4, 0.1, 0.7, 1.0], [0.6, 0.8, 0.5, 1.0], [0.3, 0.3, 0.9, 1.0],
]
MASK_F = [1.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 1.0]
UV = [
    [0.1, 0.2, 1.0, 1.0], [0.5, 0.5, 0.5, 1.0], [0.9, 0.1, 0.8, 1.0], [1.2, 0.5, 1.0, 1.0],
    [0.3, 0.7, 0.0, 1.0], [0.6, 0.4, 0.9, 1.0], [-0.1, 0.3, 1.0, 1.0], [0.8, 0.8, 0.7, 1.0],
    [0.0, 1.0, 0.6, 1.0], [0.25, 0.75, 1.0, 1.0], [0.75, 0.25, 0.4, 1.0], [0.4, 0.9, 1.0, 1.0],
    [0.5, 0.05, 0.3, 1.0], [0.95, 0.95, 1.0, 1.0], [0.2, 0.4, 0.8, 1.0], [0.7, 0.6, 0.9, 1.0],
]
OUTER_M = [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0]
INNER_M = [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]
HDR = [[p[0] * 4.0, p[1] * 3.0, p[2] * 5.0, p[3]] for p in BG]

BODY = r"""
import array, bpy, json, pathlib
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
tree = bpy.data.node_groups.new('W271CComp', 'CompositorNodeTree'); sc.compositing_node_group = tree
tree.interface.new_socket('Image', in_out='OUTPUT', socket_type='NodeSocketColor')

def make_img(name, rows):
    im = bpy.data.images.new(name, width=4, height=4, float_buffer=True, alpha=True)
    im.colorspace_settings.name = 'Non-Color'; im.alpha_mode = 'CHANNEL_PACKED'
    im.pixels.foreach_set([x for r in rows for x in r]); im.update()
    return im

bg = make_img('BG', inp['bg'])
bs = make_img('BS', inp['bokeh_small'])
mk = make_img('MK', [[v, v, v, 1.0] for v in inp['mask_f']])
uv = make_img('UV', inp['uv'])
om = make_img('OM', [[v, v, v, 1.0] for v in inp['outer_m']])
im_ = make_img('IM', [[v, v, v, 1.0] for v in inp['inner_m']])
hdr = make_img('HDR', inp['hdr'])

def run_case(label, build, res=4):
    sc.render.resolution_x = sc.render.resolution_y = res
    tree.nodes.clear()
    dst = tree.nodes.new('NodeGroupOutput')
    sock = build(tree)
    tree.links.new(sock, dst.inputs[0])
    p = D / (label + '.exr'); sc.render.filepath = str(p)
    bpy.ops.render.render(write_still=True)
    im = bpy.data.images.load(str(p), check_existing=False); im.alpha_mode = 'CHANNEL_PACKED'
    pts = list(im.pixels); bpy.data.images.remove(im)
    sc.render.resolution_x = sc.render.resolution_y = 4
    return pts

def img_node(t, im):
    n = t.nodes.new('CompositorNodeImage'); n.image = im
    return n.outputs['Image']

# Full 512x512 BokehImage written as raw float32 binary
def b_bokeh_img(t):
    n = t.nodes.new('CompositorNodeBokehImage')
    n.inputs['Flaps'].default_value = 6
    n.inputs['Angle'].default_value = 0.3
    n.inputs['Roundness'].default_value = 0.4
    n.inputs['Catadioptric Size'].default_value = 0.25
    n.inputs['Color Shift'].default_value = 0.35
    return n.outputs['Image']
bk_pts = run_case('bokeh_image_512', b_bokeh_img, res=512)
arr = array.array('f', bk_pts)
(D / 'bokeh_512_blender.bin').write_bytes(arr.tobytes())

out = {}
def pack(pts):
    return [pts[i:i+4] for i in range(0, len(pts), 4)]

def b_kuw_c(t):
    n = t.nodes.new('CompositorNodeKuwahara')
    t.links.new(img_node(t, bg), n.inputs['Image'])
    n.inputs['Type'].default_value = 'Classic'
    n.inputs['Size'].default_value = 1.0
    n.inputs['High Precision'].default_value = True
    return n.outputs['Image']
out['kuwahara_classic'] = pack(run_case('kuwahara_classic', b_kuw_c))

def b_kuw_a(t):
    n = t.nodes.new('CompositorNodeKuwahara')
    t.links.new(img_node(t, bg), n.inputs['Image'])
    n.inputs['Type'].default_value = 'Anisotropic'
    n.inputs['Size'].default_value = 2.5
    n.inputs['Uniformity'].default_value = 2
    n.inputs['Sharpness'].default_value = 0.6
    n.inputs['Eccentricity'].default_value = 1.2
    return n.outputs['Image']
out['kuwahara_anisotropic'] = pack(run_case('kuwahara_anisotropic', b_kuw_a))

def b_bokeh_blur(t):
    n = t.nodes.new('CompositorNodeBokehBlur')
    t.links.new(img_node(t, bg), n.inputs['Image'])
    t.links.new(img_node(t, bs), n.inputs['Bokeh'])
    n.inputs['Size'].default_value = 1.5
    t.links.new(img_node(t, mk), n.inputs['Mask'])
    n.inputs['Extend Bounds'].default_value = False
    return n.outputs['Image']
out['bokeh_blur_const'] = pack(run_case('bokeh_blur_const', b_bokeh_blur))

def b_lens(t, ltype, dist, disp, fit):
    n = t.nodes.new('CompositorNodeLensdist')
    t.links.new(img_node(t, bg), n.inputs['Image'])
    n.inputs['Type'].default_value = ltype
    if ltype == 'Radial':
        n.inputs['Distortion'].default_value = dist
        n.inputs['Jitter'].default_value = False
        n.inputs['Fit'].default_value = fit
    n.inputs['Dispersion'].default_value = disp
    return n.outputs['Image']
out['lens_horiz'] = pack(run_case('lens_horiz', lambda t: b_lens(t, 'Horizontal', 0.0, 0.25, False)))
out['lens_radial'] = pack(run_case('lens_radial', lambda t: b_lens(t, 'Radial', 0.3, 0.4, False)))
out['lens_radial_fit'] = pack(run_case('lens_radial_fit', lambda t: b_lens(t, 'Radial', 0.3, 0.4, True)))

def b_scale(t, sx, sy, interp, ext):
    n = t.nodes.new('CompositorNodeScale')
    t.links.new(img_node(t, bg), n.inputs['Image'])
    n.inputs['Type'].default_value = 'Relative'
    n.inputs['X'].default_value = sx; n.inputs['Y'].default_value = sy
    n.inputs['Interpolation'].default_value = interp
    n.inputs['Extension X'].default_value = ext
    n.inputs['Extension Y'].default_value = ext
    return n.outputs['Image']
out['scale_nearest_repeat'] = pack(run_case('scale_nearest_repeat', lambda t: b_scale(t, 1.5, 0.75, 'Nearest', 'Repeat')))
out['scale_bilinear_clip'] = pack(run_case('scale_bilinear_clip', lambda t: b_scale(t, 0.8, 1.25, 'Bilinear', 'Clip')))

def b_rot(t, ang, interp, ext):
    n = t.nodes.new('CompositorNodeRotate')
    t.links.new(img_node(t, bg), n.inputs['Image'])
    n.inputs['Angle'].default_value = ang
    n.inputs['Interpolation'].default_value = interp
    n.inputs['Extension X'].default_value = ext
    n.inputs['Extension Y'].default_value = ext
    return n.outputs['Image']
out['rotate_nearest'] = pack(run_case('rotate_nearest', lambda t: b_rot(t, 0.6, 'Nearest', 'Extend')))
out['rotate_bilinear'] = pack(run_case('rotate_bilinear', lambda t: b_rot(t, 0.6, 'Bilinear', 'Clip')))

def b_tr(t):
    n = t.nodes.new('CompositorNodeTransform')
    t.links.new(img_node(t, bg), n.inputs['Image'])
    n.inputs['X'].default_value = 0.5; n.inputs['Y'].default_value = -0.75
    n.inputs['Angle'].default_value = 0.4; n.inputs['Scale'].default_value = 1.2
    n.inputs['Interpolation'].default_value = 'Bilinear'
    n.inputs['Extension X'].default_value = 'Extend'
    n.inputs['Extension Y'].default_value = 'Repeat'
    return n.outputs['Image']
out['transform_bilinear'] = pack(run_case('transform_bilinear', b_tr))

def b_tm_s(t):
    n = t.nodes.new('CompositorNodeTonemap')
    t.links.new(img_node(t, hdr), n.inputs['Image'])
    n.inputs['Type'].default_value = 'Rh Simple'
    n.inputs['Key'].default_value = 0.18
    n.inputs['Balance'].default_value = 1.2
    n.inputs['Gamma'].default_value = 1.1
    return n.outputs['Image']
out['tonemap_simple'] = pack(run_case('tonemap_simple', b_tm_s))

def b_tm_p(t, inten, cont, la, ca):
    n = t.nodes.new('CompositorNodeTonemap')
    t.links.new(img_node(t, hdr), n.inputs['Image'])
    n.inputs['Type'].default_value = 'R/D Photoreceptor'
    n.inputs['Intensity'].default_value = inten
    n.inputs['Contrast'].default_value = cont
    n.inputs['Light Adaptation'].default_value = la
    n.inputs['Chromatic Adaptation'].default_value = ca
    return n.outputs['Image']
out['tonemap_photo_auto'] = pack(run_case('tonemap_photo_auto', lambda t: b_tm_p(t, 0.2, 0.0, 0.4, 0.6)))
out['tonemap_photo_fixed'] = pack(run_case('tonemap_photo_fixed', lambda t: b_tm_p(t, -0.3, 0.8, 0.7, 0.25)))

def b_muv(t, interp, ext):
    n = t.nodes.new('CompositorNodeMapUV')
    t.links.new(img_node(t, bg), n.inputs['Image'])
    t.links.new(img_node(t, uv), n.inputs['UV'])
    n.inputs['Interpolation'].default_value = interp
    n.inputs['Extension X'].default_value = ext
    n.inputs['Extension Y'].default_value = ext
    return n.outputs['Image']
out['map_uv_nearest_repeat'] = pack(run_case('map_uv_nearest_repeat', lambda t: b_muv(t, 'Nearest', 'Repeat')))
out['map_uv_bilinear_clip'] = pack(run_case('map_uv_bilinear_clip', lambda t: b_muv(t, 'Bilinear', 'Clip')))

def b_dem(t, edges, only_in):
    n = t.nodes.new('CompositorNodeDoubleEdgeMask')
    t.links.new(img_node(t, om), n.inputs['Outer Mask'])
    t.links.new(img_node(t, im_), n.inputs['Inner Mask'])
    n.inputs['Image Edges'].default_value = edges
    n.inputs['Only Inside Outer'].default_value = only_in
    return n.outputs['Mask']
out['double_edge_open'] = pack(run_case('double_edge_open', lambda t: b_dem(t, False, False)))
out['double_edge_closed'] = pack(run_case('double_edge_closed', lambda t: b_dem(t, True, True)))

(D / "reference.json").write_text(json.dumps(out, allow_nan=False), encoding="utf-8")
"""

def main():
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w271_c_cmp_") as td:
        d = Path(td)
        (d / "inputs.json").write_text(json.dumps({
            "bg": BG, "bokeh_small": BOKEH_SMALL, "mask_f": MASK_F,
            "uv": UV, "outer_m": OUTER_M, "inner_m": INNER_M, "hdr": HDR,
        }), encoding="utf-8")
        sc = d / "probe.py"
        sc.write_text(BODY, encoding="utf-8")
        subprocess.run(
            [str(BLENDER), "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(sc)],
            env=dict(os.environ, TEMP=str(d), TMP=str(d)), cwd=ROOT, check=True,
        )
        ref = json.loads((d / "reference.json").read_text(encoding="utf-8"))
        b_bk = array.array("f"); b_bk.frombytes((d / "bokeh_512_blender.bin").read_bytes())

        env = dict(os.environ, CARGO_NET_OFFLINE="true", TMP=str(ROOT / "tests"), TEMP=str(ROOT / "tests"))
        if (ROOT / "target/cargo-home/registry").exists():
            env["CARGO_HOME"] = str(ROOT / "target/cargo-home")
        r_bin = d / "bokeh_512_rust.bin"
        proc = subprocess.run(
            ["cargo", "run", "--offline", "--target-dir", "target/sub_comp", "--quiet",
             "-p", "aether_compositor", "--example", "w271_c_compositor", "--", "--bokeh-out", str(r_bin)],
            capture_output=True, text=True, encoding="utf-8", cwd=ROOT, env=env, check=True,
        )
        rust = json.loads(proc.stdout)
        r_bk = array.array("f"); r_bk.frombytes(r_bin.read_bytes())

    cases = {}
    bk_err = max(abs(x - y) for x, y in zip(r_bk, b_bk))
    cases["bokeh_image_512"] = {"pass": bk_err <= 3e-6, "max_abs_error": bk_err, "tolerance": 3e-6}
    scalar_rgb_only = {"double_edge_open", "double_edge_closed"}
    for k in ref:
        a, b = rust[k], ref[k]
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
    report = {"wave": "271_c", "blender": "5.2.2 LTS", "hash": EXPECTED_HASH, "passed": passed, "failed": failed, "cases": cases}
    (ROOT / "mapping/w271_c_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, r in cases.items() if not r["pass"]]
    print(f"w271_c: {passed}/{len(cases)} PASS, {failed} FAIL {fails}")
    for k in fails:
        r = cases[k]
        if "worst_px" in r:
            print(f"  FAIL {k}: err={r['max_abs_error']} px={r['worst_px']} rust={r['rust_px']} blender={r['blender_px']}")
        else:
            print(f"  FAIL {k}: err={r['max_abs_error']}")
    raise SystemExit(0 if failed == 0 else 1)

if __name__ == "__main__":
    main()
