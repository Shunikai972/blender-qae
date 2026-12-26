"""Wave 246: Differential parity test —
LM-63 `.ies` photometric profile parser (IesProfile) + GPU bicubic sampler (IES_WGSL via tex_rgba atlas)
vs Blender 5.2.2 LTS Cycles ShaderNodeTexIES (EXTERNAL)."""
import json
import os
import subprocess
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"

SAMPLE_IES = """IESNA:LM-63-2002
[TEST] Asymmetric Photometric Luminaire
TILT=NONE
1 1200 1.25 6 4 1 2 0.1 0.1 0.05
0.95 1.0 15.0
0 15 35 55 75 90
0 30 60 90
100 92 70 40 15 0
140 110 75 30 10 0
80 68 50 28 12 0
50 42 30 18 6 0
"""


def run_aether(ies_path, out_path):
    env = os.environ.copy()
    ch = ROOT / "target" / "cargo-home"
    if (ch / "registry").exists():
        env["CARGO_HOME"] = str(ch)
    env["TMP"] = env["TEMP"] = str(ROOT / "tests")
    exe = ROOT / "target" / "debug" / "examples" / "wave246_ies.exe"
    cmd = [str(exe), str(ies_path), str(out_path)] if exe.exists() else [
        "cargo", "run", "--offline", "-p", "aether_render", "--features", "vulkan", "--example", "wave246_ies", "--quiet", "--", str(ies_path), str(out_path)
    ]
    subprocess.run(cmd, cwd=ROOT, env=env, check=True)
    return json.loads(Path(out_path).read_text(encoding="utf-8"))


def run_blender(ies_path, out_json):
    probe = r"""
import bpy, json, sys
args = json.loads(open(sys.argv[-1], 'r', encoding='utf-8').read())
sc = bpy.context.scene
sc.render.engine = 'CYCLES'; sc.cycles.device = 'CPU'; sc.cycles.samples = 1
sc.cycles.use_adaptive_sampling = False; sc.cycles.use_denoising = False
sc.render.resolution_x = 8; sc.render.resolution_y = 8
sc.view_settings.view_transform = 'Raw'
sc.render.image_settings.file_format = 'OPEN_EXR'; sc.render.image_settings.color_depth = '32'

for ob in list(bpy.data.objects): bpy.data.objects.remove(ob, do_unlink=True)
bpy.ops.mesh.primitive_plane_add(size=4.0, location=(0, 0, 0))
pl = bpy.context.object
mat = bpy.data.materials.new("w246"); mat.use_nodes = True; pl.data.materials.append(mat)
nt = mat.node_tree
bpy.ops.object.camera_add(location=(0, 0, 5))
cam = bpy.context.object; cam.data.type = 'ORTHO'; cam.data.ortho_scale = 2.0; sc.camera = cam

cases = [
    ("ies_nadir", (0.0, 0.0, -1.0), 1.0),
    ("ies_mid_h0", (0.0, 0.5, -0.8660254), 1.0),
    ("ies_mid_asym", (0.6, 0.3, -0.74), 2.5),
    ("ies_quadrant3", (-0.7, -0.2, -0.68), 1.5),
    ("ies_interp_bicubic", (0.25, -0.45, -0.5), 0.8),
    ("ies_above_horizon_zero", (0.3, 0.4, 0.8), 1.0),
]
out = {}
for nm, d, st in cases:
    nt.nodes.clear()
    out_n = nt.nodes.new('ShaderNodeOutputMaterial')
    em = nt.nodes.new('ShaderNodeEmission')
    cv = nt.nodes.new('ShaderNodeCombineXYZ')
    cv.inputs[0].default_value, cv.inputs[1].default_value, cv.inputs[2].default_value = d
    ie = nt.nodes.new('ShaderNodeTexIES')
    ie.mode = 'EXTERNAL'
    ie.filepath = args["ies"]
    ie.inputs['Strength'].default_value = st
    nt.links.new(cv.outputs[0], ie.inputs['Vector'])
    nt.links.new(ie.outputs['Fac'], em.inputs['Color'])
    nt.links.new(em.outputs['Emission'], out_n.inputs['Surface'])
    sc.render.filepath = args["exr"]
    bpy.ops.render.render(write_still=True)
    im = bpy.data.images.load(args["exr"], check_existing=False)
    px = list(im.pixels); i = (4 * im.size[0] + 4) * 4
    out[nm] = [px[i], px[i+1], px[i+2]]
    bpy.data.images.remove(im)
open(args["out"], 'w', encoding='utf-8').write(json.dumps(out))
"""
    fd_py, py_p = tempfile.mkstemp(prefix="w246_", suffix=".py", dir=ROOT / "tests")
    fd_in, in_p = tempfile.mkstemp(prefix="w246_in_", suffix=".json", dir=ROOT / "tests")
    fd_ex, ex_p = tempfile.mkstemp(prefix="w246_", suffix=".exr", dir=ROOT / "tests")
    os.close(fd_py); os.close(fd_in); os.close(fd_ex)
    try:
        Path(py_p).write_text(probe, encoding="utf-8")
        Path(in_p).write_text(json.dumps({"ies": str(ies_path), "exr": ex_p, "out": str(out_json)}), encoding="utf-8")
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
    fd_i, i_p = tempfile.mkstemp(prefix="w246_", suffix=".ies", dir=ROOT / "tests")
    fd_a, a_p = tempfile.mkstemp(prefix="w246_a_", suffix=".json", dir=ROOT / "tests")
    fd_b, b_p = tempfile.mkstemp(prefix="w246_b_", suffix=".json", dir=ROOT / "tests")
    os.close(fd_i); os.close(fd_a); os.close(fd_b)
    try:
        Path(i_p).write_text(SAMPLE_IES, encoding="utf-8")
        aether = run_aether(i_p, a_p)
        blender = run_blender(i_p, b_p)
    finally:
        for p in (i_p, a_p, b_p):
            try:
                os.remove(p)
            except OSError:
                pass

    results = []
    passed = 0
    for nm, aobj in aether.items():
        a = aobj["gpu"]
        cpu = aobj["cpu"]
        b = blender[nm]
        max_abs = max(abs(a[i] - b[i]) for i in range(3))
        cpu_gpu = abs(cpu - a[0])
        tol = 5e-4
        ok = max_abs <= tol and cpu_gpu <= 1e-4
        if ok:
            passed += 1
        results.append({"name": nm, "aether_gpu": a, "aether_cpu": cpu, "blender": b, "max_abs": max_abs, "cpu_gpu_diff": cpu_gpu, "tolerance": tol, "pass": ok})
        print(f"[{'PASS' if ok else 'FAIL'}] {nm}: gpu={a[0]:.5f} cpu={cpu:.5f} b={b[0]:.5f} max_abs={max_abs:.6g} cpu_gpu={cpu_gpu:.6g}")

    rep = {
        "wave": 246,
        "blender_version": "5.2.2 LTS",
        "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
        "total": len(results),
        "passed": passed,
        "failed": len(results) - passed,
        "tests": results,
    }
    out_file = ROOT / "mapping" / "wave246_parity_report.json"
    out_file.write_text(json.dumps(rep, indent=2), encoding="utf-8")
    print(f"Summary: {passed}/{len(results)} PASS -> {out_file}")
    raise SystemExit(0 if passed == len(results) else 1)


if __name__ == "__main__":
    main()
