"""Wave 267 differential parity verifier for Blender 5.2.2 LTS compositor nodes lot 2:
`SeparateColor`, `CombineColor`, `Switch`, `Pixelate`, `BoxMask`, `EllipseMask`, `Split`, `LumaMatte`.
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
tree = bpy.data.node_groups.new('W267Comp', 'CompositorNodeTree'); sc.compositing_node_group = tree
tree.interface.new_socket('Image', in_out='OUTPUT', socket_type='NodeSocketColor')

def mk_img(name, rows):
    im = bpy.data.images.new(name, width=4, height=4, float_buffer=True, alpha=True)
    im.colorspace_settings.name = 'Non-Color'; im.alpha_mode = 'CHANNEL_PACKED'
    im.pixels.foreach_set([x for r in rows for x in r]); im.update()
    return im

bg = mk_img('BG', data)
fg = mk_img('FG', [[0.9, 0.1, 0.2, 1.0]] * 16)
zm = mk_img('ZM', [[0.0, 0.0, 0.0, 1.0]] * 16)

def run_case(label, build):
    tree.nodes.clear()
    s_bg = tree.nodes.new('CompositorNodeImage'); s_bg.image = bg
    s_fg = tree.nodes.new('CompositorNodeImage'); s_fg.image = fg
    s_zm = tree.nodes.new('CompositorNodeImage'); s_zm.image = zm
    dst = tree.nodes.new('NodeGroupOutput')
    sock = build(tree, s_bg.outputs['Image'], s_fg.outputs['Image'], s_zm.outputs['Image'])
    tree.links.new(sock, dst.inputs[0])
    p = D / (label + '.exr'); sc.render.filepath = str(p)
    bpy.ops.render.render(write_still=True)
    im = bpy.data.images.load(str(p), check_existing=False); im.alpha_mode = 'CHANNEL_PACKED'
    pts = list(im.pixels); bpy.data.images.remove(im)
    return [pts[i:i+4] for i in range(0, len(pts), 4)]

out = {}
out['sep_green'] = run_case('sep_green', lambda t, b, f, z: (lambda n: (t.links.new(b, n.inputs['Image']), n.outputs['Green'])[1])(t.nodes.new('CompositorNodeSeparateColor')))

def b_comb(t, b, f, z):
    sep = t.nodes.new('CompositorNodeSeparateColor'); t.links.new(b, sep.inputs['Image'])
    cmb = t.nodes.new('CompositorNodeCombineColor')
    t.links.new(sep.outputs['Blue'], cmb.inputs['Red'])
    t.links.new(sep.outputs['Red'], cmb.inputs['Green'])
    t.links.new(sep.outputs['Green'], cmb.inputs['Blue'])
    t.links.new(sep.outputs['Alpha'], cmb.inputs['Alpha'])
    return cmb.outputs['Image']
out['combine_brga'] = run_case('combine_brga', b_comb)

def b_sw(t, b, f, z, flag):
    n = t.nodes.new('CompositorNodeSwitch')
    n.inputs['Switch'].default_value = flag
    t.links.new(b, n.inputs['Off']); t.links.new(f, n.inputs['On'])
    return n.outputs['Image']
out['switch_on'] = run_case('switch_on', lambda t, b, f, z: b_sw(t, b, f, z, True))
out['switch_off'] = run_case('switch_off', lambda t, b, f, z: b_sw(t, b, f, z, False))

def b_pix(t, b, f, z, sz):
    n = t.nodes.new('CompositorNodePixelate')
    t.links.new(b, n.inputs['Color']); n.inputs['Size'].default_value = sz
    return n.outputs['Color']
out['pixelate_2'] = run_case('pixelate_2', lambda t, b, f, z: b_pix(t, b, f, z, 2))
out['pixelate_3'] = run_case('pixelate_3', lambda t, b, f, z: b_pix(t, b, f, z, 3))

def b_box(t, b, f, z):
    n = t.nodes.new('CompositorNodeBoxMask')
    n.inputs['Operation'].default_value = 'Add'
    t.links.new(z, n.inputs['Mask'])
    n.inputs['Value'].default_value = 0.75
    n.inputs['Position'].default_value = (0.5, 0.5)
    n.inputs['Size'].default_value = (0.8, 0.8)
    n.inputs['Rotation'].default_value = 0.2
    return n.outputs['Mask']
out['box_mask_add'] = run_case('box_mask_add', b_box)

def b_ell(t, b, f, z):
    n = t.nodes.new('CompositorNodeEllipseMask')
    n.inputs['Operation'].default_value = 'Add'
    t.links.new(z, n.inputs['Mask'])
    n.inputs['Value'].default_value = 0.8
    n.inputs['Position'].default_value = (0.5, 0.5)
    n.inputs['Size'].default_value = (0.9, 0.9)
    n.inputs['Rotation'].default_value = 0.0
    return n.outputs['Mask']
out['ellipse_mask_add'] = run_case('ellipse_mask_add', b_ell)

def b_split(t, b, f, z):
    n = t.nodes.new('CompositorNodeSplit')
    n.inputs['Position'].default_value = (0.5, 0.5)
    n.inputs['Rotation'].default_value = 0.35
    t.links.new(b, n.inputs['Image']); t.links.new(f, n.inputs['Image_001'])
    return n.outputs['Image']
out['split_rot'] = run_case('split_rot', b_split)

def b_lm(t, b, f, z, sock):
    n = t.nodes.new('CompositorNodeLumaMatte')
    t.links.new(b, n.inputs['Image'])
    n.inputs['Minimum'].default_value = 0.2
    n.inputs['Maximum'].default_value = 0.7
    return n.outputs[sock]
out['luma_matte_img'] = run_case('luma_matte_img', lambda t, b, f, z: b_lm(t, b, f, z, 'Image'))
out['luma_matte_mask'] = run_case('luma_matte_mask', lambda t, b, f, z: b_lm(t, b, f, z, 'Matte'))

(D / "reference.json").write_text(json.dumps(out, allow_nan=False), encoding="utf-8")
"""

def main():
    with tempfile.TemporaryDirectory(dir=ROOT / "tests", prefix="w267_cmp_") as td:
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
        ["cargo", "run", "--offline", "--quiet", "-p", "aether_compositor", "--example", "wave267_compositor"],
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
            row["rust"] = a
            row["blender"] = b
        cases[k] = row

    passed = sum(int(r["pass"]) for r in cases.values())
    failed = len(cases) - passed
    report = {"wave": 267, "blender": "5.2.2 LTS", "hash": EXPECTED_HASH, "passed": passed, "failed": failed, "cases": cases}
    (ROOT / "mapping/wave267_parity_report.json").write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    fails = [k for k, r in cases.items() if not r["pass"]]
    print(f"wave267: {passed}/{len(cases)} PASS, {failed} FAIL {fails}")
    for k in fails:
        diffs = [(i, cases[k]["rust"][i], cases[k]["blender"][i]) for i in range(16) if max(abs(x-y) for x,y in zip(cases[k]["rust"][i], cases[k]["blender"][i])) > 2e-6]
        print(f"  FAIL {k}: err={cases[k]['max_abs_error']} n_diff={len(diffs)} sample={diffs[:2]}")
    raise SystemExit(0 if failed == 0 else 1)

if __name__ == "__main__":
    main()
