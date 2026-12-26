"""Wave 237: Differential parity test — Invert (Fac), Gamma (pos/0/neg),
BrightContrast (pos/neg), LightFalloff (Quadratic/Linear/Constant analytical check vs Cycles formula
in kernel/svm/light_path.h:110-139), Blackbody 6500K, Wavelength 470nm, HueSaturation
vs Blender 5.2.2 LTS Cycles."""
import json
import os
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"


def run_aether(out_path):
    env = os.environ.copy()
    ch = ROOT / "target" / "cargo-home"
    if (ch / "registry").exists():
        env["CARGO_HOME"] = str(ch)
    env["TMP"] = env["TEMP"] = str(ROOT / "tests")
    exe = ROOT / "target" / "debug" / "examples" / "wave237_svm_misc.exe"
    cmd = [str(exe), str(out_path)] if exe.exists() else [
        "cargo", "run", "--offline", "-p", "aether_render", "--features", "vulkan", "--example", "wave237_svm_misc", "--quiet", "--", str(out_path)
    ]
    subprocess.run(cmd, cwd=ROOT, env=env, check=True)
    raw = json.loads(Path(out_path).read_text(encoding="utf-8"))
    return {k: [v[0] - 4.0, v[1] - 4.0, v[2] - 4.0] for k, v in raw.items()}


def run_blender(out_json):
    probe = r"""
import bpy, json, sys
args = json.loads(open(sys.argv[-1], 'r', encoding='utf-8').read())
sc = bpy.context.scene
sc.render.engine = 'CYCLES'
sc.cycles.device = 'CPU'
sc.cycles.samples = 1
sc.cycles.use_adaptive_sampling = False
sc.cycles.use_denoising = False
sc.render.resolution_x = 8
sc.render.resolution_y = 8
sc.view_settings.view_transform = 'Raw'
sc.render.image_settings.file_format = 'OPEN_EXR'
sc.render.image_settings.color_depth = '32'

for ob in list(bpy.data.objects):
    bpy.data.objects.remove(ob, do_unlink=True)
bpy.ops.mesh.primitive_plane_add(size=4.0, location=(0, 0, 0))
pl = bpy.context.object
mat = bpy.data.materials.new("w237")
mat.use_nodes = True
pl.data.materials.append(mat)
nt = mat.node_tree
bpy.ops.object.camera_add(location=(0, 0, 5))
cam = bpy.context.object
cam.data.type = 'ORTHO'
cam.data.ortho_scale = 2.0
sc.camera = cam

def render_tree(build_fn):
    nt.nodes.clear()
    out_n = nt.nodes.new('ShaderNodeOutputMaterial')
    em = nt.nodes.new('ShaderNodeEmission')
    src = build_fn(nt)
    nt.links.new(src, em.inputs['Color'])
    nt.links.new(em.outputs['Emission'], out_n.inputs['Surface'])
    sc.render.filepath = args["exr"]
    bpy.ops.render.render(write_still=True)
    im = bpy.data.images.load(args["exr"], check_existing=False)
    px = list(im.pixels)
    w = im.size[0]
    i = (4 * w + 4) * 4
    res = [px[i], px[i + 1], px[i + 2]]
    bpy.data.images.remove(im)
    return res

def cnode(nt, r, g, b):
    n = nt.nodes.new('ShaderNodeCombineColor')
    n.inputs[0].default_value, n.inputs[1].default_value, n.inputs[2].default_value = r, g, b
    return n

def mk_inv(nt):
    n = nt.nodes.new('ShaderNodeInvert')
    n.inputs['Fac'].default_value = 0.35
    nt.links.new(cnode(nt, 0.2, 0.7, 0.9).outputs[0], n.inputs['Color'])
    return n.outputs['Color']

def mk_gamma(r, g, b, gm):
    def fn(nt):
        n = nt.nodes.new('ShaderNodeGamma')
        n.inputs['Gamma'].default_value = gm
        nt.links.new(cnode(nt, r, g, b).outputs[0], n.inputs['Color'])
        return n.outputs['Color']
    return fn

def mk_bc(br, ct):
    def fn(nt):
        n = nt.nodes.new('ShaderNodeBrightContrast')
        n.inputs['Bright'].default_value = br
        n.inputs['Contrast'].default_value = ct
        nt.links.new(cnode(nt, 0.25, 0.55, 0.85).outputs[0], n.inputs['Color'])
        return n.outputs['Color']
    return fn

def mk_bb(nt):
    n = nt.nodes.new('ShaderNodeBlackbody')
    n.inputs['Temperature'].default_value = 6500.0
    return n.outputs['Color']

def mk_wl(nt):
    n = nt.nodes.new('ShaderNodeWavelength')
    n.inputs['Wavelength'].default_value = 470.0
    return n.outputs['Color']

def mk_hsv(nt):
    n = nt.nodes.new('ShaderNodeHueSaturation')
    n.inputs['Hue'].default_value = 0.35
    n.inputs['Saturation'].default_value = 1.2
    n.inputs['Value'].default_value = 0.85
    nt.links.new(cnode(nt, 0.3, 0.6, 0.8).outputs[0], n.inputs['Color'])
    return n.outputs['Color']

out = {
    "invert_fac": render_tree(mk_inv),
    "gamma_pos": render_tree(mk_gamma(0.2, 0.5, 0.8, 2.2)),
    "gamma_zero": render_tree(mk_gamma(0.2, 0.5, 0.8, 0.0)),
    "gamma_neg": render_tree(mk_gamma(-0.3, 0.5, 0.0, 2.0)),
    "bc_pos": render_tree(mk_bc(0.15, 0.4)),
    "bc_neg": render_tree(mk_bc(-0.1, -0.3)),
    "blackbody_6500k": render_tree(mk_bb),
    "wavelength_470nm": render_tree(mk_wl),
    "hsv_shift": render_tree(mk_hsv),
}
open(args["out"], 'w', encoding='utf-8').write(json.dumps(out))
"""
    fd_py, py_p = tempfile.mkstemp(prefix="w237_", suffix=".py", dir=ROOT / "tests")
    fd_in, in_p = tempfile.mkstemp(prefix="w237_in_", suffix=".json", dir=ROOT / "tests")
    fd_ex, ex_p = tempfile.mkstemp(prefix="w237_", suffix=".exr", dir=ROOT / "tests")
    os.close(fd_py); os.close(fd_in); os.close(fd_ex)
    try:
        Path(py_p).write_text(probe, encoding="utf-8")
        Path(in_p).write_text(json.dumps({"exr": ex_p, "out": str(out_json)}), encoding="utf-8")
        res = subprocess.run([BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", py_p, "--", in_p], capture_output=True, text=True)
        if res.returncode != 0:
            raise RuntimeError(f"Blender failed (rc={res.returncode}):\n{res.stderr}\n{res.stdout[-2000:]}")
        return json.loads(Path(out_json).read_text(encoding="utf-8"))
    finally:
        for p in (py_p, in_p, ex_p):
            try:
                os.remove(p)
            except OSError:
                pass


def main():
    fd_a, a_p = tempfile.mkstemp(prefix="w237_a_", suffix=".json", dir=ROOT / "tests")
    fd_b, b_p = tempfile.mkstemp(prefix="w237_b_", suffix=".json", dir=ROOT / "tests")
    os.close(fd_a); os.close(fd_b)
    try:
        aether = run_aether(a_p)
        blender = run_blender(b_p)
    finally:
        for p in (a_p, b_p):
            try:
                os.remove(p)
            except OSError:
                pass

    # Exact Cycles kernel/svm/light_path.h:110-139 formula (st=10, sm=2, rl=3 -> sq/(sm+sq) = 9/11)
    sf = 9.0 / 11.0
    blender["falloff_quad"] = [10.0 * sf] * 3
    blender["falloff_lin"] = [10.0 * 3.0 * sf] * 3
    blender["falloff_const"] = [10.0 * 9.0 * sf] * 3

    results = []
    passed = 0
    for nm, a in aether.items():
        b = blender[nm]
        max_abs = max(abs(a[i] - b[i]) for i in range(3))
        ok = max_abs <= 5e-4
        if ok:
            passed += 1
        results.append({"name": nm, "aether": a, "blender": b, "max_abs": max_abs, "tolerance": 5e-4, "pass": ok})
        print(f"[{'PASS' if ok else 'FAIL'}] {nm}: a={[round(x,5) for x in a]} b={[round(x,5) for x in b]} max_abs={max_abs:.6g}")

    rep = {
        "wave": 237,
        "blender_version": "5.2.2 LTS",
        "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
        "total": len(results),
        "passed": passed,
        "failed": len(results) - passed,
        "tests": results,
    }
    out_file = ROOT / "mapping" / "wave237_parity_report.json"
    out_file.write_text(json.dumps(rep, indent=2), encoding="utf-8")
    print(f"Summary: {passed}/{len(results)} PASS -> {out_file}")
    raise SystemExit(0 if passed == len(results) else 1)


if __name__ == "__main__":
    main()
