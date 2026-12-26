"""Wave 245: Differential parity test —
- VectorTransform (WORLD <-> CAMERA for POINT, VECTOR, NORMAL)
- RadialTiling fractional rounded (sides=5.4, roundness=0.4 & 1.0, all 5 sub-regions) vs Blender 5.2.2 LTS."""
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
    exe = ROOT / "target" / "debug" / "examples" / "wave245_vtransform_rt_frac.exe"
    cmd = [str(exe), str(out_path)] if exe.exists() else [
        "cargo", "run", "--offline", "-p", "aether_render", "--features", "vulkan", "--example", "wave245_vtransform_rt_frac", "--quiet", "--", str(out_path)
    ]
    subprocess.run(cmd, cwd=ROOT, env=env, check=True)
    raw = json.loads(Path(out_path).read_text(encoding="utf-8"))
    return {k: [v[0] - 20.0, v[1] - 20.0, v[2] - 20.0] for k, v in raw.items()}


def run_blender(out_json):
    probe = r"""
import bpy, json, sys, math
from mathutils import Vector

args = json.loads(open(sys.argv[-1], 'r', encoding='utf-8').read())
sc = bpy.context.scene
sc.render.engine = 'CYCLES'; sc.cycles.device = 'CPU'; sc.cycles.samples = 1
sc.cycles.use_adaptive_sampling = False; sc.cycles.use_denoising = False
sc.render.resolution_x = 8; sc.render.resolution_y = 8
sc.view_settings.view_transform = 'Raw'
sc.render.image_settings.file_format = 'OPEN_EXR'; sc.render.image_settings.color_depth = '32'

for ob in list(bpy.data.objects): bpy.data.objects.remove(ob, do_unlink=True)
bpy.ops.mesh.primitive_plane_add(size=6.0, location=(0, 0, 0))
pl = bpy.context.object
mat = bpy.data.materials.new("w245"); mat.use_nodes = True; pl.data.materials.append(mat)
nt = mat.node_tree

bpy.ops.object.camera_add(location=(3.0, -4.0, 5.0))
cam = bpy.context.object
cam.data.type = 'PERSP'; cam.data.angle = math.radians(20.0)
direction = Vector((0.0, 0.0, 0.0)) - cam.location
cam.rotation_euler = direction.to_track_quat('-Z', 'Y').to_euler()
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
    res = [px[i], px[i+1], px[i+2]]
    bpy.data.images.remove(im)
    return res

def mk_vt(v, vtype, fr, to):
    def fn(nt):
        c = nt.nodes.new('ShaderNodeCombineXYZ')
        c.inputs[0].default_value, c.inputs[1].default_value, c.inputs[2].default_value = v
        n = nt.nodes.new('ShaderNodeVectorTransform')
        n.vector_type = vtype; n.convert_from = fr; n.convert_to = to
        nt.links.new(c.outputs[0], n.inputs['Vector'])
        return n.outputs['Vector']
    return fn

def mk_rt(co, sides, rnd, norm, out_name):
    def fn(nt):
        c = nt.nodes.new('ShaderNodeCombineXYZ')
        c.inputs[0].default_value, c.inputs[1].default_value, c.inputs[2].default_value = co
        n = nt.nodes.new('ShaderNodeRadialTiling')
        n.normalize = norm; n.inputs['Sides'].default_value = sides; n.inputs['Roundness'].default_value = rnd
        nt.links.new(c.outputs[0], n.inputs['Vector'])
        return n.outputs[out_name]
    return fn

out = {
    "vt_pt_w2c": render_tree(mk_vt((1.2, -0.7, 2.3), 'POINT', 'WORLD', 'CAMERA')),
    "vt_pt_c2w": render_tree(mk_vt((0.5, -1.0, -4.0), 'POINT', 'CAMERA', 'WORLD')),
    "vt_vec_w2c": render_tree(mk_vt((1.0, 2.0, -0.5), 'VECTOR', 'WORLD', 'CAMERA')),
    "vt_vec_c2w": render_tree(mk_vt((0.3, 0.8, -1.2), 'VECTOR', 'CAMERA', 'WORLD')),
    "vt_nrm_w2c": render_tree(mk_vt((0.0, 2.0, 0.0), 'NORMAL', 'WORLD', 'CAMERA')),
    "vt_nrm_c2w": render_tree(mk_vt((0.0, 3.0, -4.0), 'NORMAL', 'CAMERA', 'WORLD')),
}
cam.location = (0, 0, 5); cam.rotation_euler = (0, 0, 0); cam.data.type = 'ORTHO'; cam.data.ortho_scale = 2.0
out.update({
    "rt_fr_reg_str_raw": render_tree(mk_rt((0.5, 0.6, 0.0), 5.4, 0.4, False, 'Segment Coordinates')),
    "rt_fr_reg_str_norm": render_tree(mk_rt((0.5, 0.6, 0.0), 5.4, 0.4, True, 'Segment Coordinates')),
    "rt_fr_reg_rnd_norm": render_tree(mk_rt((0.4, 0.8, 0.0), 5.4, 0.4, True, 'Segment Coordinates')),
    "rt_fr_irr_str_norm": render_tree(mk_rt((0.95, -0.22, 0.0), 5.4, 0.4, True, 'Segment Coordinates')),
    "rt_fr_irr_in_norm": render_tree(mk_rt((0.95, -0.05, 0.0), 5.4, 0.4, True, 'Segment Coordinates')),
    "rt_fr_irr_out_norm": render_tree(mk_rt((0.95, 0.05, 0.0), 5.4, 0.4, True, 'Segment Coordinates')),
    "rt_fr_irr_in_width": render_tree(mk_rt((0.95, -0.05, 0.0), 5.4, 0.4, False, 'Segment Width')),
    "rt_fr_full_rnd": render_tree(mk_rt((0.95, -0.22, 0.0), 5.4, 1.0, True, 'Segment Coordinates')),
})
open(args["out"], 'w', encoding='utf-8').write(json.dumps(out))
"""
    fd_py, py_p = tempfile.mkstemp(prefix="w245_", suffix=".py", dir=ROOT / "tests")
    fd_in, in_p = tempfile.mkstemp(prefix="w245_in_", suffix=".json", dir=ROOT / "tests")
    fd_ex, ex_p = tempfile.mkstemp(prefix="w245_", suffix=".exr", dir=ROOT / "tests")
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
    fd_a, a_p = tempfile.mkstemp(prefix="w245_a_", suffix=".json", dir=ROOT / "tests")
    fd_b, b_p = tempfile.mkstemp(prefix="w245_b_", suffix=".json", dir=ROOT / "tests")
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
        "wave": 245,
        "blender_version": "5.2.2 LTS",
        "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
        "total": len(results),
        "passed": passed,
        "failed": len(results) - passed,
        "tests": results,
    }
    out_file = ROOT / "mapping" / "wave245_parity_report.json"
    out_file.write_text(json.dumps(rep, indent=2), encoding="utf-8")
    print(f"Summary: {passed}/{len(results)} PASS -> {out_file}")
    raise SystemExit(0 if passed == len(results) else 1)


if __name__ == "__main__":
    main()
