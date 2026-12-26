"""Wave 244: Differential parity test —
- Exact Cycles Bump (svm/displace.h:63-86: Strength, Distance, Invert)
- AmbientOcclusion Only Local (ignoring neighbor wall object)
- Exact Cycles BevelNormal (svm/bevel.h:29-325: cube edge & flat face) vs Blender 5.2.2 LTS."""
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
    exe = ROOT / "target" / "debug" / "examples" / "wave244_bump_ao_bevel.exe"
    cmd = [str(exe), str(out_path)] if exe.exists() else [
        "cargo", "run", "--offline", "-p", "aether_render", "--features", "vulkan", "--example", "wave244_bump_ao_bevel", "--quiet", "--", str(out_path)
    ]
    subprocess.run(cmd, cwd=ROOT, env=env, check=True)
    raw = json.loads(Path(out_path).read_text(encoding="utf-8"))
    return {k: [v[0] - 4.0, v[1] - 4.0, v[2] - 4.0] for k, v in raw.items()}


def run_blender(out_json):
    probe = r"""
import bpy, json, sys, math
args = json.loads(open(sys.argv[-1], 'r', encoding='utf-8').read())
sc = bpy.context.scene
sc.render.engine = 'CYCLES'
sc.cycles.device = 'CPU'
sc.cycles.use_adaptive_sampling = False
sc.cycles.use_denoising = False
sc.render.resolution_x = 8
sc.render.resolution_y = 8
sc.view_settings.view_transform = 'Raw'
sc.render.image_settings.file_format = 'OPEN_EXR'
sc.render.image_settings.color_depth = '32'

def clear_all():
    for ob in list(bpy.data.objects):
        bpy.data.objects.remove(ob, do_unlink=True)

def render_center(mat, spp=1):
    sc.cycles.samples = spp
    sc.render.filepath = args["exr"]
    bpy.ops.render.render(write_still=True)
    im = bpy.data.images.load(args["exr"], check_existing=False)
    px = list(im.pixels)
    i = (4 * im.size[0] + 4) * 4
    res = [px[i], px[i + 1], px[i + 2]]
    bpy.data.images.remove(im)
    return res

def mk_mat(name, build_fn):
    mat = bpy.data.materials.new(name); mat.use_nodes = True
    nt = mat.node_tree; nt.nodes.clear()
    out_n = nt.nodes.new('ShaderNodeOutputMaterial')
    em = nt.nodes.new('ShaderNodeEmission')
    src = build_fn(nt)
    nt.links.new(src, em.inputs['Color'])
    nt.links.new(em.outputs['Emission'], out_n.inputs['Surface'])
    return mat

out = {}
# 1. Bump node
clear_all()
bpy.ops.mesh.primitive_plane_add(size=4.0, location=(0, 0, 0))
pl = bpy.context.object
bpy.ops.object.camera_add(location=(0.35, 0.0, 5.0))
cam = bpy.context.object; cam.data.type = 'ORTHO'; cam.data.ortho_scale = 0.01; sc.camera = cam

def mk_bump(st, ds, inv):
    def fn(nt):
        tc = nt.nodes.new('ShaderNodeTexCoord')
        sp = nt.nodes.new('ShaderNodeSeparateXYZ')
        ml = nt.nodes.new('ShaderNodeMath'); ml.operation = 'MULTIPLY'; ml.inputs[1].default_value = 2.0
        sn = nt.nodes.new('ShaderNodeMath'); sn.operation = 'SINE'
        bm = nt.nodes.new('ShaderNodeBump')
        bm.invert = inv
        bm.inputs['Strength'].default_value = st
        bm.inputs['Distance'].default_value = ds
        nt.links.new(tc.outputs['Object'], sp.inputs['Vector'])
        nt.links.new(sp.outputs['X'], ml.inputs[0])
        nt.links.new(ml.outputs[0], sn.inputs[0])
        nt.links.new(sn.outputs[0], bm.inputs['Height'])
        return bm.outputs['Normal']
    return fn

for nm, st, ds, inv in [
    ("bump_str1_dist05", 1.0, 0.5, False),
    ("bump_str03_dist20", 0.3, 2.0, False),
    ("bump_invert", 0.7, 1.2, True),
]:
    pl.data.materials.clear(); pl.data.materials.append(mk_mat(nm, mk_bump(st, ds, inv)))
    out[nm] = render_center(None, spp=1)

# 2. AO Only Local
clear_all()
bpy.ops.mesh.primitive_plane_add(size=8.0, location=(0, 0, 0))
g = bpy.context.object
wm = bpy.data.meshes.new("ao_wall"); wm.from_pydata([(0.5,-4,0),(0.5,4,0),(0.5,4,2),(0.5,-4,2)], [], [(0,1,2,3)])
wall = bpy.data.objects.new("ao_wall", wm); sc.collection.objects.link(wall)
def mk_ao_loc(nt):
    n = nt.nodes.new('ShaderNodeAmbientOcclusion'); n.samples = 16; n.only_local = True; n.inputs['Distance'].default_value = 2.0
    return n.outputs['AO']
g.data.materials.append(mk_mat("ao_loc", mk_ao_loc))
bpy.ops.object.camera_add(location=(0.25, -0.25, 5.0))
cam = bpy.context.object; cam.data.type = 'PERSP'; cam.data.angle = math.radians(2.0); sc.camera = cam
out["ao_only_local_ignores_wall"] = render_center(None, spp=16)

# 3. BevelNormal on cube edge and flat center
clear_all()
bpy.ops.mesh.primitive_cube_add(size=2.0, location=(0, 0, 0))
cube = bpy.context.object
def mk_bev(nt):
    n = nt.nodes.new('ShaderNodeBevel'); n.samples = 16; n.inputs['Radius'].default_value = 0.3
    return n.outputs['Normal']
cube.data.materials.append(mk_mat("bev", mk_bev))
bpy.ops.object.camera_add(location=(0.95, 0.0, 5.0))
cam = bpy.context.object; cam.data.type = 'ORTHO'; cam.data.ortho_scale = 0.005; sc.camera = cam
out["bevel_cube_edge"] = render_center(None, spp=64)
cam.location = (0.0, 0.0, 5.0)
out["bevel_cube_flat"] = render_center(None, spp=8)

open(args["out"], 'w', encoding='utf-8').write(json.dumps(out))
"""
    fd_py, py_p = tempfile.mkstemp(prefix="w244_", suffix=".py", dir=ROOT / "tests")
    fd_in, in_p = tempfile.mkstemp(prefix="w244_in_", suffix=".json", dir=ROOT / "tests")
    fd_ex, ex_p = tempfile.mkstemp(prefix="w244_", suffix=".exr", dir=ROOT / "tests")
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
    fd_a, a_p = tempfile.mkstemp(prefix="w244_a_", suffix=".json", dir=ROOT / "tests")
    fd_b, b_p = tempfile.mkstemp(prefix="w244_b_", suffix=".json", dir=ROOT / "tests")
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
        tol = 0.04 if nm == "bevel_cube_edge" else 2e-3
        ok = max_abs <= tol
        if ok:
            passed += 1
        results.append({"name": nm, "aether": a, "blender": b, "max_abs": max_abs, "tolerance": tol, "pass": ok})
        print(f"[{'PASS' if ok else 'FAIL'}] {nm}: a={[round(x,5) for x in a]} b={[round(x,5) for x in b]} max_abs={max_abs:.6g}")

    rep = {
        "wave": 244,
        "blender_version": "5.2.2 LTS",
        "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
        "total": len(results),
        "passed": passed,
        "failed": len(results) - passed,
        "tests": results,
    }
    out_file = ROOT / "mapping" / "wave244_parity_report.json"
    out_file.write_text(json.dumps(rep, indent=2), encoding="utf-8")
    print(f"Summary: {passed}/{len(results)} PASS -> {out_file}")
    raise SystemExit(0 if passed == len(results) else 1)


if __name__ == "__main__":
    main()
