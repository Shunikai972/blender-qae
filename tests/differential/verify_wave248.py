"""Wave 248: Differential parity test —
GpuLight::PointSphere, SpotSphere, AreaDisk, and AreaEllipse vs Blender 5.2.2 LTS Cycles."""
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
    exe = ROOT / "target" / "debug" / "examples" / "wave248_lights_full.exe"
    cmd = [str(exe), str(out_path)] if exe.exists() else [
        "cargo", "run", "--offline", "-p", "aether_render", "--features", "vulkan", "--example", "wave248_lights_full", "--quiet", "--", str(out_path)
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
sc.cycles.max_bounces = 1; sc.cycles.diffuse_bounces = 1
sc.render.resolution_x = 8; sc.render.resolution_y = 8
sc.view_settings.view_transform = 'Raw'
sc.render.image_settings.file_format = 'OPEN_EXR'; sc.render.image_settings.color_depth = '32'

def clear_all():
    for ob in list(bpy.data.objects): bpy.data.objects.remove(ob, do_unlink=True)

def make_matte(name, col):
    mat = bpy.data.materials.new(name); mat.use_nodes = True
    nt = mat.node_tree; nt.nodes.clear()
    out_n = nt.nodes.new('ShaderNodeOutputMaterial')
    df = nt.nodes.new('ShaderNodeBsdfDiffuse')
    df.inputs['Color'].default_value = (col[0], col[1], col[2], 1.0)
    nt.links.new(df.outputs['BSDF'], out_n.inputs['Surface'])
    return mat

def black_world():
    w = sc.world; w.use_nodes = True; nt = w.node_tree; nt.nodes.clear()
    wo = nt.nodes.new('ShaderNodeOutputWorld'); bg = nt.nodes.new('ShaderNodeBackground')
    bg.inputs['Strength'].default_value = 0.0
    nt.links.new(bg.outputs['Background'], wo.inputs['Surface'])

def add_wall():
    m = bpy.data.meshes.new("wall")
    verts = [(-4,1,0),(4,1,0),(4,1.5,0),(-4,1.5,0),(-4,1,1.5),(4,1,1.5),(4,1.5,1.5),(-4,1.5,1.5)]
    faces = [(0,3,2,1),(4,5,6,7),(0,1,5,4),(2,3,7,6),(0,4,7,3),(1,2,6,5)]
    m.from_pydata(verts, [], faces)
    ob = bpy.data.objects.new("wall", m); sc.collection.objects.link(ob)
    ob.data.materials.append(make_matte("w", (0.0, 0.0, 0.0)))
    return ob

def render_avg(spp=512):
    sc.cycles.samples = spp; sc.render.filepath = args["exr"]
    bpy.ops.render.render(write_still=True)
    im = bpy.data.images.load(args["exr"], check_existing=False)
    px = list(im.pixels); n = len(px) // 4
    s = [0.0, 0.0, 0.0]
    for k in range(n):
        s[0] += px[k*4]; s[1] += px[k*4+1]; s[2] += px[k*4+2]
    bpy.data.images.remove(im)
    return [s[0]/n, s[1]/n, s[2]/n]

out = {}
def setup_base(with_wall):
    clear_all(); black_world()
    bpy.ops.mesh.primitive_plane_add(size=80.0, location=(0, 0, 0))
    bpy.context.object.data.materials.append(make_matte("g", (0.8, 0.8, 0.8)))
    if with_wall: add_wall()
    bpy.ops.object.camera_add(location=(0, 0, 5))
    cam = bpy.context.object; cam.data.angle = math.radians(0.5); sc.camera = cam

# 1. PointSphere lit
setup_base(False)
bpy.ops.object.light_add(type='POINT', location=(0, 0, 2.5))
lt = bpy.context.object; lt.data.color = (1.0, 0.9, 0.8); lt.data.energy = 200.0
lt.data.shadow_soft_size = 0.8; lt.data.use_soft_falloff = False
out["point_sphere_lit"] = render_avg()

# 2. PointSphere penumbra
setup_base(True)
bpy.ops.object.light_add(type='POINT', location=(0, 2.0, 3.0))
lt = bpy.context.object; lt.data.color = (1.0, 1.0, 1.0); lt.data.energy = 250.0
lt.data.shadow_soft_size = 0.8; lt.data.use_soft_falloff = False
out["point_sphere_penumbra"] = render_avg()

# 3. SpotSphere penumbra
setup_base(True)
bpy.ops.object.light_add(type='SPOT', location=(0, 2.0, 3.0))
lt = bpy.context.object; lt.data.color = (0.9, 1.0, 0.85); lt.data.energy = 250.0
lt.data.spot_size = math.radians(60.0); lt.data.spot_blend = 0.3
lt.data.shadow_soft_size = 0.7; lt.data.use_soft_falloff = False
lt.rotation_euler = Vector((0.0, -2.0, -3.0)).normalized().to_track_quat('-Z', 'Y').to_euler()
out["spot_sphere_penumbra"] = render_avg()

# 4. AreaDisk
setup_base(False)
bpy.ops.object.light_add(type='AREA', location=(0, 0, 2.5))
lt = bpy.context.object; lt.data.shape = 'DISK'; lt.data.size = 1.6
lt.data.color = (1.0, 0.85, 0.7); lt.data.energy = 150.0; lt.data.normalize = True
out["area_disk_lit"] = render_avg()

# 5. AreaEllipse
setup_base(False)
bpy.ops.object.light_add(type='AREA', location=(0, 0, 2.5))
lt = bpy.context.object; lt.data.shape = 'ELLIPSE'; lt.data.size = 3.0; lt.data.size_y = 1.0
lt.data.color = (0.8, 0.9, 1.0); lt.data.energy = 150.0; lt.data.normalize = True
out["area_ellipse_lit"] = render_avg()

open(args["out"], 'w', encoding='utf-8').write(json.dumps(out))
"""
    fd_py, py_p = tempfile.mkstemp(prefix="w248_", suffix=".py", dir=ROOT / "tests")
    fd_in, in_p = tempfile.mkstemp(prefix="w248_in_", suffix=".json", dir=ROOT / "tests")
    fd_ex, ex_p = tempfile.mkstemp(prefix="w248_", suffix=".exr", dir=ROOT / "tests")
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
    fd_a, a_p = tempfile.mkstemp(prefix="w248_a_", suffix=".json", dir=ROOT / "tests")
    fd_b, b_p = tempfile.mkstemp(prefix="w248_b_", suffix=".json", dir=ROOT / "tests")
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
        "wave": 248,
        "blender_version": "5.2.2 LTS",
        "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
        "total": len(results),
        "passed": passed,
        "failed": len(results) - passed,
        "tests": results,
    }
    out_file = ROOT / "mapping" / "wave248_parity_report.json"
    out_file.write_text(json.dumps(rep, indent=2), encoding="utf-8")
    print(f"Summary: {passed}/{len(results)} PASS -> {out_file}")
    raise SystemExit(0 if passed == len(results) else 1)


if __name__ == "__main__":
    main()
