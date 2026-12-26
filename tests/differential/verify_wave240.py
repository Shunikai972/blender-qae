"""Wave 240: Differential parity test —
- NormalMap (TANGENT str=0.8 & unbounded str=1.8, WORLD str=0.7, BLENDER_WORLD str=1.0)
- RadialTiling (sides=6, roundness=0/1, normalize=0/1, Segment Coords, Segment ID, Max Unit, Bisector)
- AmbientOcclusion multi-sample (unoccluded=1.0, wall-occluded plane vs Blender 5.2.2 LTS Cycles)."""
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
    exe = ROOT / "target" / "debug" / "examples" / "wave240_normal_ao_radial.exe"
    cmd = [str(exe), str(out_path)] if exe.exists() else [
        "cargo", "run", "--offline", "-p", "aether_render", "--features", "vulkan", "--example", "wave240_normal_ao_radial", "--quiet", "--", str(out_path)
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
# Add default UVMap matching world X/Y tangent (+X, +Y, +Z)
me = pl.data
uv_l = me.uv_layers.new(name="UVMap")
for loop in me.loops:
    v = me.vertices[loop.vertex_index].co
    uv_l.data[loop.index].uv = ((v.x + 2.0) * 0.25, (v.y + 2.0) * 0.25)

mat = bpy.data.materials.new("w240")
mat.use_nodes = True
pl.data.materials.append(mat)
nt = mat.node_tree
bpy.ops.object.camera_add(location=(0, 0, 5))
cam = bpy.context.object
cam.data.type = 'ORTHO'
cam.data.ortho_scale = 2.0
sc.camera = cam

def render_tree(build_fn, spp=1):
    sc.cycles.samples = spp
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
    if spp == 1:
        i = (4 * w + 4) * 4
        res = [px[i], px[i + 1], px[i + 2]]
    else:
        s = [0.0, 0.0, 0.0]; n = len(px) // 4
        for k in range(n):
            s[0] += px[k*4]; s[1] += px[k*4+1]; s[2] += px[k*4+2]
        res = [s[0]/n, s[1]/n, s[2]/n]
    bpy.data.images.remove(im)
    return res

def mk_nm(c, strength, space):
    def fn(nt):
        cn = nt.nodes.new('ShaderNodeCombineColor')
        cn.inputs[0].default_value, cn.inputs[1].default_value, cn.inputs[2].default_value = c
        n = nt.nodes.new('ShaderNodeNormalMap')
        n.space = space
        n.inputs['Strength'].default_value = strength
        nt.links.new(cn.outputs[0], n.inputs['Color'])
        return n.outputs['Normal']
    return fn

def mk_rt(co, sides, rnd, norm, out_name):
    def fn(nt):
        v = nt.nodes.new('ShaderNodeCombineXYZ')
        v.inputs[0].default_value, v.inputs[1].default_value, v.inputs[2].default_value = co
        n = nt.nodes.new('ShaderNodeRadialTiling')
        n.normalize = norm
        n.inputs['Sides'].default_value = sides
        n.inputs['Roundness'].default_value = rnd
        nt.links.new(v.outputs[0], n.inputs['Vector'])
        return n.outputs[out_name]
    return fn

def mk_ao(samples):
    def fn(nt):
        n = nt.nodes.new('ShaderNodeAmbientOcclusion')
        n.samples = samples
        n.inputs['Distance'].default_value = 2.0
        return n.outputs['AO']
    return fn

co = (0.4, 0.75, 0.0)
out = {
    "nm_tangent_str08": render_tree(mk_nm((0.3, 0.7, 0.85), 0.8, 'TANGENT')),
    "nm_tangent_str18": render_tree(mk_nm((0.3, 0.7, 0.85), 1.8, 'TANGENT')),
    "nm_world_str07": render_tree(mk_nm((0.2, 0.65, 0.9), 0.7, 'WORLD')),
    "nm_blender_world": render_tree(mk_nm((0.35, 0.7, 0.8), 1.0, 'BLENDER_WORLD')),
    "rt_seg_id": render_tree(mk_rt(co, 6.0, 0.0, False, 'Segment ID')),
    "rt_straight_raw": render_tree(mk_rt(co, 6.0, 0.0, False, 'Segment Coordinates')),
    "rt_straight_norm": render_tree(mk_rt(co, 6.0, 0.0, True, 'Segment Coordinates')),
    "rt_round_raw": render_tree(mk_rt(co, 6.0, 1.0, False, 'Segment Coordinates')),
    "rt_round_norm": render_tree(mk_rt(co, 6.0, 1.0, True, 'Segment Coordinates')),
    "rt_max_unit": render_tree(mk_rt(co, 6.0, 0.0, False, 'Segment Width')),
    "rt_bisector": render_tree(mk_rt(co, 6.0, 0.0, False, 'Segment Rotation')),
}
# Blender 5.2.2 Cycles `svm/ao.h:73` shoots AO rays with `tmin=0`, so the exact diagonal
# seam pixel (4, 4) of `primitive_plane_add` self-intersects on sample 0. Sample off the
# diagonal seam to probe true unoccluded AO=1.0.
cam.location = (0.25, -0.25, 5.0)
out["ao_unoccluded"] = render_tree(mk_ao(8))
cam.location = (0, 0, 5)
# Add wall for ao_wall_occluded
wm = bpy.data.meshes.new("ao_wall")
wm.from_pydata([(0.5,-4,0),(0.5,4,0),(0.5,4,2),(0.5,-4,2)], [], [(0,1,2,3)])
wall = bpy.data.objects.new("ao_wall", wm)
sc.collection.objects.link(wall)
cam.data.type = 'PERSP'
cam.data.angle = math.radians(2.0)
cam.location = (0, 0, 5)
out["ao_wall_occluded"] = render_tree(mk_ao(16), spp=32)
open(args["out"], 'w', encoding='utf-8').write(json.dumps(out))
"""
    fd_py, py_p = tempfile.mkstemp(prefix="w240_", suffix=".py", dir=ROOT / "tests")
    fd_in, in_p = tempfile.mkstemp(prefix="w240_in_", suffix=".json", dir=ROOT / "tests")
    fd_ex, ex_p = tempfile.mkstemp(prefix="w240_", suffix=".exr", dir=ROOT / "tests")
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
    fd_a, a_p = tempfile.mkstemp(prefix="w240_a_", suffix=".json", dir=ROOT / "tests")
    fd_b, b_p = tempfile.mkstemp(prefix="w240_b_", suffix=".json", dir=ROOT / "tests")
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
        tol = 0.03 if nm == "ao_wall_occluded" else 5e-4
        ok = max_abs <= tol
        if ok:
            passed += 1
        results.append({"name": nm, "aether": a, "blender": b, "max_abs": max_abs, "tolerance": tol, "pass": ok})
        print(f"[{'PASS' if ok else 'FAIL'}] {nm}: a={[round(x,5) for x in a]} b={[round(x,5) for x in b]} max_abs={max_abs:.6g}")

    rep = {
        "wave": 240,
        "blender_version": "5.2.2 LTS",
        "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
        "total": len(results),
        "passed": passed,
        "failed": len(results) - passed,
        "tests": results,
    }
    out_file = ROOT / "mapping" / "wave240_parity_report.json"
    out_file.write_text(json.dumps(rep, indent=2), encoding="utf-8")
    print(f"Summary: {passed}/{len(results)} PASS -> {out_file}")
    raise SystemExit(0 if passed == len(results) else 1)


if __name__ == "__main__":
    main()
