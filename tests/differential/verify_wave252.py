"""Wave 252 differential verification against Blender 5.2.2 LTS Cycles:
- Wireframe use_pixel_size = True (near, far, tilted)
- Clamp MINMAX & RANGE modes (including min > max)."""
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
    exe = ROOT / "target" / "debug" / "examples" / "wave252_wireframe_px_clamp.exe"
    cmd = [str(exe), str(out_path)] if exe.exists() else [
        "cargo", "run", "--offline", "-p", "aether_render", "--features", "vulkan", "--example", "wave252_wireframe_px_clamp", "--quiet", "--", str(out_path)
    ]
    subprocess.run(cmd, cwd=ROOT, env=env, check=True)
    return json.loads(Path(out_path).read_text(encoding="utf-8"))


def run_blender(out_json):
    probe = r"""
import bpy, json, sys, math
from mathutils import Vector

args = json.loads(open(sys.argv[-1], 'r', encoding='utf-8').read())
sc = bpy.context.scene
sc.render.engine = 'CYCLES'; sc.cycles.device = 'CPU'
sc.cycles.use_adaptive_sampling = False; sc.cycles.use_denoising = False
sc.cycles.max_bounces = 1; sc.cycles.pixel_filter_type = 'BOX'; sc.cycles.filter_width = 1.0
sc.view_settings.view_transform = 'Raw'
sc.render.image_settings.file_format = 'OPEN_EXR'; sc.render.image_settings.color_depth = '32'

def setup_common(res, loc, fov_deg):
    for ob in list(bpy.data.objects): bpy.data.objects.remove(ob, do_unlink=True)
    w = sc.world; w.use_nodes = True; nt = w.node_tree; nt.nodes.clear()
    wo = nt.nodes.new('ShaderNodeOutputWorld'); bg = nt.nodes.new('ShaderNodeBackground')
    bg.inputs['Strength'].default_value = 0.0
    nt.links.new(bg.outputs['Background'], wo.inputs['Surface'])
    bpy.ops.mesh.primitive_plane_add(size=4.0, location=(0, 0, 0))
    plane = bpy.context.object
    sc.render.resolution_x = res; sc.render.resolution_y = res
    bpy.ops.object.camera_add(location=loc)
    cam = bpy.context.object
    cam.data.sensor_fit = 'VERTICAL'; cam.data.angle = math.radians(fov_deg)
    cam.rotation_euler = (Vector((0, 0, 0)) - Vector(loc)).to_track_quat('-Z', 'Y').to_euler()
    sc.camera = cam
    return plane

def render_avg(spp=16):
    sc.cycles.samples = spp; sc.render.filepath = args["exr"]
    bpy.ops.render.render(write_still=True)
    im = bpy.data.images.load(args["exr"], check_existing=False)
    px = list(im.pixels); n = len(px) // 4
    s = [sum(px[k*4+c] for k in range(n))/n for c in range(3)]
    bpy.data.images.remove(im)
    return s

def wire_case(loc, size):
    plane = setup_common(64, loc, 50.0)
    mat = bpy.data.materials.new("w"); mat.use_nodes = True; nt = mat.node_tree; nt.nodes.clear()
    out_n = nt.nodes.new('ShaderNodeOutputMaterial')
    em = nt.nodes.new('ShaderNodeEmission')
    wf = nt.nodes.new('ShaderNodeWireframe'); wf.use_pixel_size = True; wf.inputs['Size'].default_value = size
    nt.links.new(wf.outputs['Fac'], em.inputs['Color'])
    nt.links.new(em.outputs['Emission'], out_n.inputs['Surface'])
    plane.data.materials.append(mat)
    v = render_avg(16)
    return [v[0], v[0], v[0]]

def clamp_case(val, mn, mx, mode):
    plane = setup_common(8, (0, 0, 4), 0.5)
    mat = bpy.data.materials.new("c"); mat.use_nodes = True; nt = mat.node_tree; nt.nodes.clear()
    out_n = nt.nodes.new('ShaderNodeOutputMaterial')
    em = nt.nodes.new('ShaderNodeEmission')
    cl = nt.nodes.new('ShaderNodeClamp'); cl.clamp_type = mode
    cl.inputs['Value'].default_value = val; cl.inputs['Min'].default_value = mn; cl.inputs['Max'].default_value = mx
    nt.links.new(cl.outputs['Result'], em.inputs['Color'])
    nt.links.new(em.outputs['Emission'], out_n.inputs['Surface'])
    plane.data.materials.append(mat)
    return render_avg(16)

out = {
    "wire_px_near": wire_case((0, 0, 4), 4.0),
    "wire_px_far": wire_case((0, 0, 8), 4.0),
    "wire_px_tilted": wire_case((0, -3, 3), 2.5),
    "clamp_minmax_ok": clamp_case(0.85, 0.2, 0.7, 'MINMAX'),
    "clamp_minmax_inv": clamp_case(0.5, 0.8, 0.3, 'MINMAX'),
    "clamp_range_inv_mid": clamp_case(0.5, 0.8, 0.3, 'RANGE'),
    "clamp_range_inv_lo": clamp_case(0.1, 0.8, 0.3, 'RANGE'),
    "clamp_range_inv_hi": clamp_case(1.2, 0.8, 0.3, 'RANGE'),
}
open(args["out"], 'w', encoding='utf-8').write(json.dumps(out))
"""
    fd_py, py_p = tempfile.mkstemp(prefix="w252_", suffix=".py", dir=ROOT / "tests")
    fd_in, in_p = tempfile.mkstemp(prefix="w252_in_", suffix=".json", dir=ROOT / "tests")
    fd_ex, ex_p = tempfile.mkstemp(prefix="w252_", suffix=".exr", dir=ROOT / "tests")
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
    fd_a, a_p = tempfile.mkstemp(prefix="w252_a_", suffix=".json", dir=ROOT / "tests")
    fd_b, b_p = tempfile.mkstemp(prefix="w252_b_", suffix=".json", dir=ROOT / "tests")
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

    results = []
    passed = 0
    for nm, a in aether.items():
        b = blender[nm]
        max_abs = max(abs(a[i] - b[i]) for i in range(3))
        tol = 0.02 if nm.startswith("wire_") else 1e-4
        ok = max_abs <= tol
        if ok:
            passed += 1
        results.append({"name": nm, "aether": a, "blender": b, "max_abs": max_abs, "tol": tol, "pass": ok})
        print(f"[{'PASS' if ok else 'FAIL'}] {nm}: a={[round(x,6) for x in a]} b={[round(x,6) for x in b]} max_abs={max_abs:.6f}")

    rep = {
        "wave": 252,
        "blender_version": "5.2.2 LTS",
        "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
        "total": len(results),
        "passed": passed,
        "failed": len(results) - passed,
        "tests": results,
    }
    out_file = ROOT / "mapping" / "wave252_parity_report.json"
    out_file.write_text(json.dumps(rep, indent=2), encoding="utf-8")
    print(f"Summary: {passed}/{len(results)} PASS -> {out_file}")
    raise SystemExit(0 if passed == len(results) else 1)


if __name__ == "__main__":
    main()
