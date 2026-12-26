"""Wave 249: Differential parity test —
- Urena 2013 spherical-rectangle sampling on large close AreaRect (16 SPP)
- AreaRectSpread (40 deg center, 60 deg off-axis, 180 deg full, 50 deg volume) vs Blender 5.2.2 LTS Cycles."""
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
    exe = ROOT / "target" / "debug" / "examples" / "wave249_area_spread_urena.exe"
    cmd = [str(exe), str(out_path)] if exe.exists() else [
        "cargo", "run", "--offline", "-p", "aether_render", "--features", "vulkan", "--example", "wave249_area_spread_urena", "--quiet", "--", str(out_path)
    ]
    subprocess.run(cmd, cwd=ROOT, env=env, check=True)
    return json.loads(Path(out_path).read_text(encoding="utf-8"))


def run_blender(out_json):
    probe = r"""
import bpy, json, sys, math

args = json.loads(open(sys.argv[-1], 'r', encoding='utf-8').read())
sc = bpy.context.scene
sc.render.engine = 'CYCLES'; sc.cycles.device = 'CPU'
sc.cycles.use_adaptive_sampling = False; sc.cycles.use_denoising = False
sc.cycles.max_bounces = 1; sc.cycles.diffuse_bounces = 1; sc.cycles.volume_bounces = 0
sc.render.resolution_x = 8; sc.render.resolution_y = 8
sc.view_settings.view_transform = 'Raw'
sc.render.image_settings.file_format = 'OPEN_EXR'; sc.render.image_settings.color_depth = '32'

def clear_all():
    for ob in list(bpy.data.objects): bpy.data.objects.remove(ob, do_unlink=True)

def black_world():
    w = sc.world; w.use_nodes = True; nt = w.node_tree; nt.nodes.clear()
    wo = nt.nodes.new('ShaderNodeOutputWorld'); bg = nt.nodes.new('ShaderNodeBackground')
    bg.inputs['Strength'].default_value = 0.0
    nt.links.new(bg.outputs['Background'], wo.inputs['Surface'])

def make_matte(name, col):
    mat = bpy.data.materials.new(name); mat.use_nodes = True
    nt = mat.node_tree; nt.nodes.clear()
    out_n = nt.nodes.new('ShaderNodeOutputMaterial')
    df = nt.nodes.new('ShaderNodeBsdfDiffuse')
    df.inputs['Color'].default_value = (col[0], col[1], col[2], 1.0)
    nt.links.new(df.outputs['BSDF'], out_n.inputs['Surface'])
    return mat

def render_avg(spp=256):
    sc.cycles.samples = spp; sc.render.filepath = args["exr"]
    bpy.ops.render.render(write_still=True)
    im = bpy.data.images.load(args["exr"], check_existing=False)
    px = list(im.pixels); n = len(px) // 4
    s = [0.0, 0.0, 0.0]
    for k in range(n):
        s[0] += px[k*4]; s[1] += px[k*4+1]; s[2] += px[k*4+2]
    bpy.data.images.remove(im)
    return [s[0]/n, s[1]/n, s[2]/n]

def setup_area(loc, sx, sy, col, energy, spread_deg, cam_x=0.0):
    clear_all(); black_world()
    bpy.ops.mesh.primitive_plane_add(size=80.0, location=(0, 0, 0))
    bpy.context.object.data.materials.append(make_matte("g", (0.8, 0.8, 0.8)))
    bpy.ops.object.light_add(type='AREA', location=loc)
    lt = bpy.context.object
    lt.data.shape = 'RECTANGLE'; lt.data.size = sx; lt.data.size_y = sy
    lt.data.color = col; lt.data.energy = energy; lt.data.normalize = True
    lt.data.spread = math.radians(spread_deg)
    bpy.ops.object.camera_add(location=(cam_x, 0, 5))
    cam = bpy.context.object; cam.data.angle = math.radians(0.5); sc.camera = cam

out = {}
setup_area((0, 0, 1.5), 4.0, 4.0, (1.0, 0.9, 0.8), 120.0, 180.0)
out["urena_close_rect_16spp"] = render_avg(256)

setup_area((0, 0, 2.5), 1.0, 1.0, (1.0, 0.95, 0.9), 80.0, 40.0)
out["area_spread40_center"] = render_avg(256)

setup_area((0, 0, 2.5), 1.0, 1.0, (0.8, 0.9, 1.0), 100.0, 60.0, cam_x=0.8)
out["area_spread60_offaxis"] = render_avg(256)

setup_area((0, 0, 2.5), 2.0, 1.0, (0.9, 1.0, 0.85), 120.0, 180.0)
out["area_spread180_full"] = render_avg(256)

# Volume scatter under spread=50 deg area light
clear_all(); black_world()
vmat = bpy.data.materials.new("vol"); vmat.use_nodes = True
vnt = vmat.node_tree; vnt.nodes.clear()
vout = vnt.nodes.new('ShaderNodeOutputMaterial')
vs = vnt.nodes.new('ShaderNodeVolumeScatter')
vs.inputs['Color'].default_value = (1.0, 1.0, 1.0, 1.0)
vs.inputs['Density'].default_value = 0.4
vs.inputs['Anisotropy'].default_value = 0.0
vnt.links.new(vs.outputs['Volume'], vout.inputs['Volume'])
m = bpy.data.meshes.new("vcube")
m.from_pydata([(-1,-1,-1),(1,-1,-1),(1,1,-1),(-1,1,-1),(-1,-1,1),(1,-1,1),(1,1,1),(-1,1,1)], [], [(0,3,2,1),(4,5,6,7),(0,1,5,4),(2,3,7,6),(0,4,7,3),(1,2,6,5)])
vc = bpy.data.objects.new("vcube", m); sc.collection.objects.link(vc); vc.data.materials.append(vmat)
bpy.ops.object.light_add(type='AREA', location=(0, 0, 2.5))
lt = bpy.context.object; lt.data.shape = 'RECTANGLE'; lt.data.size = 1.0; lt.data.size_y = 1.0
lt.data.color = (1.0, 0.7, 0.4); lt.data.energy = 200.0; lt.data.normalize = True
lt.data.spread = math.radians(50.0)
bpy.ops.object.camera_add(location=(0.0, -4.0, 0.0))
cam = bpy.context.object; cam.rotation_euler = (math.radians(90.0), 0.0, 0.0)
cam.data.angle = math.radians(5.0); sc.camera = cam
out["area_spread50_volume"] = render_avg(256)

open(args["out"], 'w', encoding='utf-8').write(json.dumps(out))
"""
    fd_py, py_p = tempfile.mkstemp(prefix="w249_", suffix=".py", dir=ROOT / "tests")
    fd_in, in_p = tempfile.mkstemp(prefix="w249_in_", suffix=".json", dir=ROOT / "tests")
    fd_ex, ex_p = tempfile.mkstemp(prefix="w249_", suffix=".exr", dir=ROOT / "tests")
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
    fd_a, a_p = tempfile.mkstemp(prefix="w249_a_", suffix=".json", dir=ROOT / "tests")
    fd_b, b_p = tempfile.mkstemp(prefix="w249_b_", suffix=".json", dir=ROOT / "tests")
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
        max_rel = max(abs(a[i] - b[i]) / max(abs(b[i]), 1e-4) for i in range(3))
        tol_rel = 0.03
        ok = max_rel <= tol_rel
        if ok:
            passed += 1
        results.append({"name": nm, "aether": a, "blender": b, "max_abs": max_abs, "max_rel": max_rel, "tol_rel": tol_rel, "pass": ok})
        print(f"[{'PASS' if ok else 'FAIL'}] {nm}: a={[round(x,5) for x in a]} b={[round(x,5) for x in b]} max_rel={max_rel*100:.3f}%")

    rep = {
        "wave": 249,
        "blender_version": "5.2.2 LTS",
        "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
        "total": len(results),
        "passed": passed,
        "failed": len(results) - passed,
        "tests": results,
    }
    out_file = ROOT / "mapping" / "wave249_parity_report.json"
    out_file.write_text(json.dumps(rep, indent=2), encoding="utf-8")
    print(f"Summary: {passed}/{len(results)} PASS -> {out_file}")
    raise SystemExit(0 if passed == len(results) else 1)


if __name__ == "__main__":
    main()
