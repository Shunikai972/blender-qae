"""Wave 241: Differential parity test —
- RadialTiling beveled integer polygon (sides=6, roundness=0.4)
- RadialTiling fractional sides (sides=5.4, roundness=0.0, regular & irregular last segment)
- Wireframe exact metric half-width edge distance (use_pixel_size=False, size=0.6) vs Blender 5.2.2 LTS Cycles."""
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
    exe = ROOT / "target" / "debug" / "examples" / "wave241_radial_wire.exe"
    cmd = [str(exe), str(out_path)] if exe.exists() else [
        "cargo", "run", "--offline", "-p", "aether_render", "--features", "vulkan", "--example", "wave241_radial_wire", "--quiet", "--", str(out_path)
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
mat = bpy.data.materials.new("w241")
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
    i = (4 * im.size[0] + 4) * 4
    res = [px[i], px[i + 1], px[i + 2]]
    bpy.data.images.remove(im)
    return res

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

co_round = (0.9, 0.08, 0.0)
co_str = (0.7, 0.45, 0.0)
co_reg = (0.5, 0.6, 0.0)
co_irr = (0.95, -0.2, 0.0)
out = {
    "rt_bev_round_raw": render_tree(mk_rt(co_round, 6.0, 0.4, False, 'Segment Coordinates')),
    "rt_bev_round_norm": render_tree(mk_rt(co_round, 6.0, 0.4, True, 'Segment Coordinates')),
    "rt_bev_str_raw": render_tree(mk_rt(co_str, 6.0, 0.4, False, 'Segment Coordinates')),
    "rt_bev_str_norm": render_tree(mk_rt(co_str, 6.0, 0.4, True, 'Segment Coordinates')),
    "rt_bev_width": render_tree(mk_rt(co_round, 6.0, 0.4, False, 'Segment Width')),
    "rt_frac_reg_raw": render_tree(mk_rt(co_reg, 5.4, 0.0, False, 'Segment Coordinates')),
    "rt_frac_reg_norm": render_tree(mk_rt(co_reg, 5.4, 0.0, True, 'Segment Coordinates')),
    "rt_frac_irr_raw": render_tree(mk_rt(co_irr, 5.4, 0.0, False, 'Segment Coordinates')),
    "rt_frac_irr_norm": render_tree(mk_rt(co_irr, 5.4, 0.0, True, 'Segment Coordinates')),
    "rt_frac_irr_id": render_tree(mk_rt(co_irr, 5.4, 0.0, False, 'Segment ID')),
    "rt_frac_irr_width": render_tree(mk_rt(co_irr, 5.4, 0.0, False, 'Segment Width')),
    "rt_frac_irr_rot": render_tree(mk_rt(co_irr, 5.4, 0.0, False, 'Segment Rotation')),
}

bpy.data.objects.remove(pl, do_unlink=True)
tm = bpy.data.meshes.new("wire_tri")
tm.from_pydata([(-2, -1, 0), (2, -1, 0), (0, 3, 0)], [], [(0, 1, 2)])
tri = bpy.data.objects.new("wire_tri", tm)
sc.collection.objects.link(tri)
tri.data.materials.append(mat)
cam.data.ortho_scale = 0.02
def mk_wf():
    def fn(nt):
        n = nt.nodes.new('ShaderNodeWireframe')
        n.use_pixel_size = False
        n.inputs['Size'].default_value = 0.6
        return n.outputs['Fac']
    return fn

for nm, px, py in [("wire_edge_hit", 0.0, -0.80), ("wire_edge_near_miss", 0.0, -0.60), ("wire_center_miss", 0.0, 0.50)]:
    cam.location = (px, py, 5.0)
    out[nm] = render_tree(mk_wf())

open(args["out"], 'w', encoding='utf-8').write(json.dumps(out))
"""
    fd_py, py_p = tempfile.mkstemp(prefix="w241_", suffix=".py", dir=ROOT / "tests")
    fd_in, in_p = tempfile.mkstemp(prefix="w241_in_", suffix=".json", dir=ROOT / "tests")
    fd_ex, ex_p = tempfile.mkstemp(prefix="w241_", suffix=".exr", dir=ROOT / "tests")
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
    fd_a, a_p = tempfile.mkstemp(prefix="w241_a_", suffix=".json", dir=ROOT / "tests")
    fd_b, b_p = tempfile.mkstemp(prefix="w241_b_", suffix=".json", dir=ROOT / "tests")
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
        tol = 5e-4
        ok = max_abs <= tol
        if ok:
            passed += 1
        results.append({"name": nm, "aether": a, "blender": b, "max_abs": max_abs, "tolerance": tol, "pass": ok})
        print(f"[{'PASS' if ok else 'FAIL'}] {nm}: a={[round(x,5) for x in a]} b={[round(x,5) for x in b]} max_abs={max_abs:.6g}")

    rep = {
        "wave": 241,
        "blender_version": "5.2.2 LTS",
        "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
        "total": len(results),
        "passed": passed,
        "failed": len(results) - passed,
        "tests": results,
    }
    out_file = ROOT / "mapping" / "wave241_parity_report.json"
    out_file.write_text(json.dumps(rep, indent=2), encoding="utf-8")
    print(f"Summary: {passed}/{len(results)} PASS -> {out_file}")
    raise SystemExit(0 if passed == len(results) else 1)


if __name__ == "__main__":
    main()
