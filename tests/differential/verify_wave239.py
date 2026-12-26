"""Wave 239: End-to-end differential parity test —
Pure-Rust Hosek-Wilkie & Nishita (MS/SS/Sun Disc) skies baked into GpuEnvMap (CDF MIS)
and path-traced on AMD Radeon RX 6600 Vulkan vs Blender 5.2.2 LTS Cycles World Shader."""
import json
import math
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
    exe = ROOT / "target" / "debug" / "examples" / "wave239_sky_world_pt.exe"
    cmd = [str(exe), str(out_path)] if exe.exists() else [
        "cargo", "run", "--offline", "-p", "aether_render", "--features", "vulkan", "--example", "wave239_sky_world_pt", "--quiet", "--", str(out_path)
    ]
    subprocess.run(cmd, cwd=ROOT, env=env, check=True)
    return json.loads(Path(out_path).read_text(encoding="utf-8"))


def run_blender(out_json):
    probe = r"""
import bpy, json, math, sys
from mathutils import Vector
args = json.loads(open(sys.argv[-1], 'r', encoding='utf-8').read())
sc = bpy.context.scene
sc.render.engine = 'CYCLES'
sc.cycles.device = 'CPU'
sc.cycles.use_adaptive_sampling = False
sc.cycles.use_denoising = False
sc.cycles.max_bounces = 2
sc.cycles.diffuse_bounces = 2
sc.render.resolution_x = 32
sc.render.resolution_y = 32
sc.view_settings.view_transform = 'Raw'
sc.render.image_settings.file_format = 'OPEN_EXR'
sc.render.image_settings.color_depth = '32'

for ob in list(bpy.data.objects):
    bpy.data.objects.remove(ob, do_unlink=True)

bpy.ops.mesh.primitive_plane_add(size=80.0, location=(0, 0, 0))
ground = bpy.context.object
mat = bpy.data.materials.new("ground")
mat.use_nodes = True
nt = mat.node_tree; nt.nodes.clear()
mo = nt.nodes.new('ShaderNodeOutputMaterial')
md = nt.nodes.new('ShaderNodeBsdfDiffuse')
md.inputs['Color'].default_value = (0.8, 0.8, 0.8, 1.0)
nt.links.new(md.outputs['BSDF'], mo.inputs['Surface'])
ground.data.materials.append(mat)

bm = bpy.data.meshes.new("blocker")
x0, x1, y0, y1, z0, z1 = 0.5, 1.5, 0.9, 1.9, 0.0, 3.0
bm.from_pydata([(x0,y0,z0),(x1,y0,z0),(x1,y1,z0),(x0,y1,z0),(x0,y0,z1),(x1,y0,z1),(x1,y1,z1),(x0,y1,z1)], [],
               [(0,3,2,1),(4,5,6,7),(0,1,5,4),(2,3,7,6),(0,4,7,3),(1,2,6,5)])
blocker = bpy.data.objects.new("blocker", bm)
sc.collection.objects.link(blocker)
bmat = bpy.data.materials.new("blocker")
bmat.use_nodes = True
bnt = bmat.node_tree; bnt.nodes.clear()
bo = bnt.nodes.new('ShaderNodeOutputMaterial')
bd = bnt.nodes.new('ShaderNodeBsdfDiffuse')
bd.inputs['Color'].default_value = (0.1, 0.1, 0.1, 1.0)
bnt.links.new(bd.outputs['BSDF'], bo.inputs['Surface'])
blocker.data.materials.append(bmat)

bpy.ops.object.camera_add(location=(0, 0, 5))
cam = bpy.context.object
cam.data.angle = math.radians(20.0)
sc.camera = cam

w = bpy.data.worlds.new("w239")
sc.world = w
wnt = w.node_tree

def setup_sky(fn):
    wnt.nodes.clear()
    wo = wnt.nodes.new('ShaderNodeOutputWorld')
    wbg = wnt.nodes.new('ShaderNodeBackground')
    ws = wnt.nodes.new('ShaderNodeTexSky')
    fn(ws)
    wnt.links.new(ws.outputs['Color'], wbg.inputs['Color'])
    wnt.links.new(wbg.outputs['Background'], wo.inputs['Surface'])

def render_avg(pos, target, spp, show_blocker):
    blocker.hide_render = not show_blocker
    cam.location = pos
    cam.rotation_euler = (Vector(target) - Vector(pos)).to_track_quat('-Z', 'Y').to_euler()
    sc.cycles.samples = spp
    sc.render.filepath = args["exr"]
    bpy.ops.render.render(write_still=True)
    im = bpy.data.images.load(args["exr"], check_existing=False)
    px = list(im.pixels)
    ww = im.size[0]
    s = [0.0, 0.0, 0.0]; n = 0
    for y in range(12, 20):
        for x in range(12, 20):
            i = (y * ww + x) * 4
            s[0] += px[i]; s[1] += px[i + 1]; s[2] += px[i + 2]; n += 1
    bpy.data.images.remove(im)
    return [s[0] / n, s[1] / n, s[2] / n]

out = {}
eh = math.radians(35.0); ah = math.radians(40.0)
def cfg_hosek(ws):
    ws.sky_type = 'HOSEK_WILKIE'
    ws.sun_direction = (math.cos(eh) * math.cos(ah), math.cos(eh) * math.sin(ah), math.sin(eh))
    ws.turbidity = 2.5; ws.ground_albedo = 0.3
setup_sky(cfg_hosek)
out["hosek_world_diffuse_ground"] = render_avg((0,0,5), (0,0,0), 256, False)
e2, a2 = math.radians(20.0), math.radians(120.0)
out["hosek_world_sky_ray"] = render_avg((0,0,2), (math.cos(e2)*math.cos(a2)*10, math.cos(e2)*math.sin(a2)*10, 2+math.sin(e2)*10), 16, False)

def cfg_nishita(mode, sun_disc=False):
    def fn(ws):
        ws.sky_type = mode
        ws.sun_disc = sun_disc
        ws.sun_size = math.radians(2.5)
        ws.sun_intensity = 0.5
        ws.sun_elevation = math.radians(30.0)
        ws.sun_rotation = math.radians(35.0)
        ws.altitude = 200.0
        ws.air_density = 1.0
        ws.aerosol_density = 1.2
        ws.ozone_density = 1.0
    return fn

setup_sky(cfg_nishita('MULTIPLE_SCATTERING', False))
out["nishita_ms_world_diffuse_ground"] = render_avg((0,0,5), (0,0,0), 256, False)
setup_sky(cfg_nishita('SINGLE_SCATTERING', False))
out["nishita_ss_world_diffuse_ground"] = render_avg((0,0,5), (0,0,0), 256, False)
setup_sky(cfg_nishita('MULTIPLE_SCATTERING', True))
out["nishita_ms_sun_lit"] = render_avg((2.5,2.5,5), (2.5,2.5,0), 256, True)
out["nishita_ms_sun_shadow"] = render_avg((0,0,5), (0,0,0), 256, True)
open(args["out"], 'w', encoding='utf-8').write(json.dumps(out))
"""
    fd_py, py_p = tempfile.mkstemp(prefix="w239_", suffix=".py", dir=ROOT / "tests")
    fd_in, in_p = tempfile.mkstemp(prefix="w239_in_", suffix=".json", dir=ROOT / "tests")
    fd_ex, ex_p = tempfile.mkstemp(prefix="w239_", suffix=".exr", dir=ROOT / "tests")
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
    fd_a, a_p = tempfile.mkstemp(prefix="w239_a_", suffix=".json", dir=ROOT / "tests")
    fd_b, b_p = tempfile.mkstemp(prefix="w239_b_", suffix=".json", dir=ROOT / "tests")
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
        # Path-traced sky irradiance with 128x64/512x256 baked equirectangular map + MC sampling variance
        tol_rel = 0.15 if nm in ("nishita_ms_sun_lit", "nishita_ms_sun_shadow") else 0.06
        ok = (max_rel <= tol_rel) or (max_abs <= 5e-3)
        if ok:
            passed += 1
        results.append({"name": nm, "aether": a, "blender": b, "max_abs": max_abs, "max_rel": max_rel, "tol_rel": tol_rel, "pass": ok})
        print(f"[{'PASS' if ok else 'FAIL'}] {nm}: a={[round(x,4) for x in a]} b={[round(x,4) for x in b]} max_abs={max_abs:.5g} max_rel={max_rel:.4%}")

    # Also verify shadow contrast explicitly (same ratio check vs Blender sun shadow!)
    a_ratio = aether["nishita_ms_sun_shadow"][0] / max(aether["nishita_ms_sun_lit"][0], 1e-6)
    b_ratio = blender["nishita_ms_sun_shadow"][0] / max(blender["nishita_ms_sun_lit"][0], 1e-6)
    sh_ok = (aether["nishita_ms_sun_shadow"][0] < aether["nishita_ms_sun_lit"][0] * 0.6) and (abs(a_ratio - b_ratio) <= 0.03)
    results.append({"name": "nishita_sun_disc_casts_shadow", "lit_r": aether["nishita_ms_sun_lit"][0], "shadow_r": aether["nishita_ms_sun_shadow"][0], "aether_ratio": a_ratio, "blender_ratio": b_ratio, "pass": sh_ok})
    if sh_ok:
        passed += 1
    print(f"[{'PASS' if sh_ok else 'FAIL'}] nishita_sun_disc_casts_shadow: lit={aether['nishita_ms_sun_lit'][0]:.4f} shadow={aether['nishita_ms_sun_shadow'][0]:.4f} ratio={a_ratio:.4f} (blender={b_ratio:.4f})")

    rep = {
        "wave": 239,
        "blender_version": "5.2.2 LTS",
        "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
        "total": len(results),
        "passed": passed,
        "failed": len(results) - passed,
        "tests": results,
    }
    out_file = ROOT / "mapping" / "wave239_parity_report.json"
    out_file.write_text(json.dumps(rep, indent=2), encoding="utf-8")
    print(f"Summary: {passed}/{len(results)} PASS -> {out_file}")
    raise SystemExit(0 if passed == len(results) else 1)


if __name__ == "__main__":
    main()
