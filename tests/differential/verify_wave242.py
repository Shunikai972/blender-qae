"""Wave 242: Differential parity test —
- GpuLight::Sun colored hard directional irradiance & soft disc penumbra (angle=20 deg)
- Nishita MS sun-guided split at SPP=32 vs Blender 5.2.2 LTS Cycles sun_disc=True
- GpuLight::Sun single-scatter volumetric beam vs Blender 5.2.2 LTS Cycles Volume Scatter."""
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
    exe = ROOT / "target" / "debug" / "examples" / "wave242_sun_guided.exe"
    cmd = [str(exe), str(out_path)] if exe.exists() else [
        "cargo", "run", "--offline", "-p", "aether_render", "--features", "vulkan", "--example", "wave242_sun_guided", "--quiet", "--", str(out_path)
    ]
    subprocess.run(cmd, cwd=ROOT, env=env, check=True)
    return json.loads(Path(out_path).read_text(encoding="utf-8"))


def run_blender(out_json):
    probe = r"""
import bpy, json, sys, math
from mathutils import Vector

args = json.loads(open(sys.argv[-1], 'r', encoding='utf-8').read())
sc = bpy.context.scene
sc.render.engine = 'CYCLES'
sc.cycles.device = 'CPU'
sc.cycles.use_adaptive_sampling = False
sc.cycles.use_denoising = False
sc.cycles.max_bounces = 2
sc.cycles.diffuse_bounces = 2
sc.cycles.volume_bounces = 0
sc.view_settings.view_transform = 'Raw'
sc.render.image_settings.file_format = 'OPEN_EXR'
sc.render.image_settings.color_depth = '32'

def clear_all():
    for ob in list(bpy.data.objects):
        bpy.data.objects.remove(ob, do_unlink=True)

def make_matte(name, col):
    mat = bpy.data.materials.new(name)
    mat.use_nodes = True
    nt = mat.node_tree; nt.nodes.clear()
    out_n = nt.nodes.new('ShaderNodeOutputMaterial')
    df = nt.nodes.new('ShaderNodeBsdfDiffuse')
    df.inputs['Color'].default_value = (col[0], col[1], col[2], 1.0)
    nt.links.new(df.outputs['BSDF'], out_n.inputs['Surface'])
    return mat

def set_black_world():
    w = sc.world
    w.use_nodes = True
    nt = w.node_tree; nt.nodes.clear()
    out_n = nt.nodes.new('ShaderNodeOutputWorld')
    bg = nt.nodes.new('ShaderNodeBackground')
    bg.inputs['Color'].default_value = (0, 0, 0, 1)
    bg.inputs['Strength'].default_value = 0.0
    nt.links.new(bg.outputs['Background'], out_n.inputs['Surface'])

def render_avg(res, spp, x0, x1, y0, y1):
    sc.render.resolution_x = res
    sc.render.resolution_y = res
    sc.cycles.samples = spp
    sc.render.filepath = args["exr"]
    bpy.ops.render.render(write_still=True)
    im = bpy.data.images.load(args["exr"], check_existing=False)
    px = list(im.pixels)
    w = im.size[0]
    s = [0.0, 0.0, 0.0]; n = 0
    for y in range(y0, y1):
        for x in range(x0, x1):
            i = (y * w + x) * 4
            s[0] += px[i]; s[1] += px[i+1]; s[2] += px[i+2]; n += 1
    bpy.data.images.remove(im)
    return [s[0]/n, s[1]/n, s[2]/n]

def add_box(name, x0, x1, y0, y1, z0, z1, mat):
    m = bpy.data.meshes.new(name)
    verts = [(x0,y0,z0),(x1,y0,z0),(x1,y1,z0),(x0,y1,z0),(x0,y0,z1),(x1,y0,z1),(x1,y1,z1),(x0,y1,z1)]
    faces = [(0,3,2,1),(4,5,6,7),(0,1,5,4),(2,3,7,6),(0,4,7,3),(1,2,6,5)]
    m.from_pydata(verts, [], faces)
    ob = bpy.data.objects.new(name, m)
    sc.collection.objects.link(ob)
    ob.data.materials.append(mat)
    return ob

def aim_sun(ob, to_sun):
    # Blender SUN shines along local -Z, so local +Z points toward the sun.
    v = Vector(to_sun).normalized()
    ob.rotation_euler = v.to_track_quat('Z', 'Y').to_euler()

out = {}
# 1. Colored hard sun
clear_all(); set_black_world()
bpy.ops.mesh.primitive_plane_add(size=80.0, location=(0, 0, 0))
bpy.context.object.data.materials.append(make_matte("g", (0.8, 0.8, 0.8)))
bpy.ops.object.light_add(type='SUN', location=(0, 0, 10))
sun = bpy.context.object
sun.data.color = (1.0, 0.75, 0.5); sun.data.energy = 5.0; sun.data.angle = 0.0
aim_sun(sun, (0.0, math.cos(math.radians(30)), math.sin(math.radians(30))))
bpy.ops.object.camera_add(location=(0, 0, 5))
cam = bpy.context.object; cam.data.angle = math.radians(20); sc.camera = cam
out["sun_hard_diffuse"] = render_avg(16, 32, 4, 12, 4, 12)

# 2. Soft sun disc penumbra (angle=20 deg)
add_box("wall", -4.0, 4.0, 3.464, 4.0, 0.0, 2.0, make_matte("w", (0.0, 0.0, 0.0)))
sun.data.color = (1.0, 1.0, 1.0); sun.data.energy = 4.0; sun.data.angle = math.radians(20.0)
cam.data.angle = math.radians(0.5)
out["sun_soft_penumbra"] = render_avg(8, 256, 2, 6, 2, 6)

# 3. Nishita MS sun_disc=True lit & shadow
clear_all()
bpy.ops.mesh.primitive_plane_add(size=80.0, location=(0, 0, 0))
bpy.context.object.data.materials.append(make_matte("g", (0.8, 0.8, 0.8)))
add_box("blocker", 0.5, 1.5, 0.9, 1.9, 0.0, 3.0, make_matte("b", (0.1, 0.1, 0.1)))
w = sc.world; w.use_nodes = True; nt = w.node_tree; nt.nodes.clear()
out_n = nt.nodes.new('ShaderNodeOutputWorld'); bg = nt.nodes.new('ShaderNodeBackground')
sky = nt.nodes.new('ShaderNodeTexSky')
sky.sky_type = 'MULTIPLE_SCATTERING'; sky.sun_disc = True
sky.sun_size = math.radians(2.5); sky.sun_intensity = 0.5
sky.sun_elevation = math.radians(30.0); sky.sun_rotation = math.radians(35.0)
sky.altitude = 200.0; sky.air_density = 1.0; sky.aerosol_density = 1.2; sky.ozone_density = 1.0
nt.links.new(sky.outputs['Color'], bg.inputs['Color'])
nt.links.new(bg.outputs['Background'], out_n.inputs['Surface'])
bpy.ops.object.camera_add(location=(2.5, 2.5, 5.0))
cam = bpy.context.object; cam.data.angle = math.radians(20); sc.camera = cam
out["nishita_guided_lit_32spp"] = render_avg(32, 256, 12, 20, 12, 20)
cam.location = (0.0, 0.0, 5.0)
out["nishita_guided_shadow_32spp"] = render_avg(32, 256, 12, 20, 12, 20)

# 4. Colored Sun volumetric single-scatter slab [-1..1]^3
clear_all(); set_black_world()
vmat = bpy.data.materials.new("vol"); vmat.use_nodes = True
vnt = vmat.node_tree; vnt.nodes.clear()
vout = vnt.nodes.new('ShaderNodeOutputMaterial')
vs = vnt.nodes.new('ShaderNodeVolumeScatter')
vs.inputs['Color'].default_value = (0.9, 0.95, 1.0, 1.0)
vs.inputs['Density'].default_value = 0.5
vs.inputs['Anisotropy'].default_value = 0.0
vnt.links.new(vs.outputs['Volume'], vout.inputs['Volume'])
add_box("vcube", -1.0, 1.0, -1.0, 1.0, -1.0, 1.0, vmat)
bpy.ops.object.light_add(type='SUN', location=(0, 0, 10))
sun = bpy.context.object
sun.data.color = (1.0, 0.6, 0.3); sun.data.energy = 8.0; sun.data.angle = 0.0
aim_sun(sun, (1.0, 0.0, 0.0))
bpy.ops.object.camera_add(location=(0.0, -4.0, 0.0))
cam = bpy.context.object; cam.rotation_euler = (math.radians(90.0), 0.0, 0.0)
cam.data.angle = math.radians(5.0); sc.camera = cam
out["sun_volume_scatter"] = render_avg(8, 128, 2, 6, 2, 6)

open(args["out"], 'w', encoding='utf-8').write(json.dumps(out))
"""
    fd_py, py_p = tempfile.mkstemp(prefix="w242_", suffix=".py", dir=ROOT / "tests")
    fd_in, in_p = tempfile.mkstemp(prefix="w242_in_", suffix=".json", dir=ROOT / "tests")
    fd_ex, ex_p = tempfile.mkstemp(prefix="w242_", suffix=".exr", dir=ROOT / "tests")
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
    fd_a, a_p = tempfile.mkstemp(prefix="w242_a_", suffix=".json", dir=ROOT / "tests")
    fd_b, b_p = tempfile.mkstemp(prefix="w242_b_", suffix=".json", dir=ROOT / "tests")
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
        tol_rel = 0.01 if nm == "sun_hard_diffuse" else (0.04 if nm == "sun_soft_penumbra" else 0.05)
        ok = max_rel <= tol_rel
        if ok:
            passed += 1
        results.append({"name": nm, "aether": a, "blender": b, "max_abs": max_abs, "max_rel": max_rel, "tol_rel": tol_rel, "pass": ok})
        print(f"[{'PASS' if ok else 'FAIL'}] {nm}: a={[round(x,5) for x in a]} b={[round(x,5) for x in b]} max_rel={max_rel*100:.3f}%")

    rep = {
        "wave": 242,
        "blender_version": "5.2.2 LTS",
        "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
        "total": len(results),
        "passed": passed,
        "failed": len(results) - passed,
        "tests": results,
    }
    out_file = ROOT / "mapping" / "wave242_parity_report.json"
    out_file.write_text(json.dumps(rep, indent=2), encoding="utf-8")
    print(f"Summary: {passed}/{len(results)} PASS -> {out_file}")
    raise SystemExit(0 if passed == len(results) else 1)


if __name__ == "__main__":
    main()
