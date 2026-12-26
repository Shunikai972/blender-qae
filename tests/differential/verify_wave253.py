"""Wave 253 differential verification against Blender 5.2.2 LTS Cycles:
- 2-strategy GGX MIS on metallic & dielectric Principled BSDF at low roughness (0.03-0.05)
- Exact Cycles fresnel_f82_Fss energy preservation on Thin Film conductor HDR peak."""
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
    exe = ROOT / "target" / "debug" / "examples" / "wave253_spec_mis_thinfilm.exe"
    cmd = [str(exe), str(out_path)] if exe.exists() else [
        "cargo", "run", "--offline", "-p", "aether_render", "--features", "vulkan", "--example", "wave253_spec_mis_thinfilm", "--quiet", "--", str(out_path)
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
sc.cycles.max_bounces = 1; sc.cycles.diffuse_bounces = 1; sc.cycles.glossy_bounces = 1
sc.render.resolution_x = 8; sc.render.resolution_y = 8
sc.view_settings.view_transform = 'Raw'
sc.render.image_settings.file_format = 'OPEN_EXR'; sc.render.image_settings.color_depth = '32'

def setup(col, metal, rough, floats, light_fn, cam_loc=(0, -3.0, 2.5), spp=256):
    for ob in list(bpy.data.objects): bpy.data.objects.remove(ob, do_unlink=True)
    w = sc.world; w.use_nodes = True; nt = w.node_tree; nt.nodes.clear()
    wo = nt.nodes.new('ShaderNodeOutputWorld'); bg = nt.nodes.new('ShaderNodeBackground')
    bg.inputs['Strength'].default_value = 0.0
    nt.links.new(bg.outputs['Background'], wo.inputs['Surface'])
    bpy.ops.mesh.primitive_plane_add(size=80.0, location=(0, 0, 0))
    plane = bpy.context.object
    mat = bpy.data.materials.new("m"); mat.use_nodes = True; nt = mat.node_tree; nt.nodes.clear()
    out_n = nt.nodes.new('ShaderNodeOutputMaterial')
    bs = nt.nodes.new('ShaderNodeBsdfPrincipled')
    bs.inputs['Base Color'].default_value = (*col, 1.0)
    bs.inputs['Metallic'].default_value = metal
    bs.inputs['Roughness'].default_value = rough
    for k, v in floats.items(): bs.inputs[k].default_value = v
    nt.links.new(bs.outputs['BSDF'], out_n.inputs['Surface'])
    plane.data.materials.append(mat)
    light_fn()
    bpy.ops.object.camera_add(location=cam_loc)
    cam = bpy.context.object; cam.data.angle = math.radians(0.5)
    cam.rotation_euler = (Vector((0, 0, 0)) - Vector(cam_loc)).to_track_quat('-Z', 'Y').to_euler()
    sc.camera = cam
    sc.cycles.samples = spp; sc.render.filepath = args["exr"]
    bpy.ops.render.render(write_still=True)
    im = bpy.data.images.load(args["exr"], check_existing=False)
    px = list(im.pixels); n = len(px) // 4
    s = [sum(px[k*4+c] for k in range(n))/n for c in range(3)]
    bpy.data.images.remove(im)
    return s

def pt():
    bpy.ops.object.light_add(type='POINT', location=(0, 2.5, 2.5))
    lt = bpy.context.object; lt.data.color=(1.0, 0.95, 0.9); lt.data.energy=220.0
    lt.data.shadow_soft_size=0.6; lt.data.use_soft_falloff=False

def rect():
    bpy.ops.object.light_add(type='AREA', location=(0, 3.0, 2.5))
    lt = bpy.context.object; lt.data.shape='RECTANGLE'; lt.data.size=2.0; lt.data.size_y=2.0
    lt.data.color=(1,1,1); lt.data.energy=150.0; lt.data.normalize=True

def disk():
    bpy.ops.object.light_add(type='AREA', location=(0, 2.8, 2.4))
    lt = bpy.context.object; lt.data.shape='DISK'; lt.data.size=1.8
    lt.data.color=(1.0, 0.98, 0.94); lt.data.energy=180.0; lt.data.normalize=True

def spot():
    bpy.ops.object.light_add(type='SPOT', location=(0, 2.5, 2.5))
    lt = bpy.context.object; lt.data.color=(1.0, 0.95, 0.9); lt.data.energy=260.0
    lt.data.shadow_soft_size=0.6; lt.data.spot_size=math.radians(55.0); lt.data.spot_blend=0.3
    lt.data.use_soft_falloff=False
    lt.rotation_euler = Vector((0, -2.5, -2.5)).to_track_quat('-Z', 'Y').to_euler()

def pt_front():
    bpy.ops.object.light_add(type='POINT', location=(0, 0, 2.5))
    lt = bpy.context.object; lt.data.color=(1,1,1); lt.data.energy=40.0
    lt.data.shadow_soft_size=0.0; lt.data.use_soft_falloff=False

out = {
    "metal_r003_point_sphere": setup((0.9, 0.72, 0.45), 1.0, 0.03, {}, pt),
    "metal_r005_area_rect": setup((0.85, 0.85, 0.92), 1.0, 0.05, {}, rect),
    "diel_r003_point_sphere": setup((0.15, 0.35, 0.65), 0.0, 0.03, {}, pt),
    "diel_r004_area_disk": setup((0.2, 0.5, 0.3), 0.0, 0.04, {}, disk),
    "coat_diel_r003_spot_sphere": setup((0.25, 0.3, 0.5), 0.0, 0.03, {"Coat Weight": 1.0, "Coat Roughness": 0.03}, spot),
    "metal_thin_film_f82_fss_peak": setup((0.9, 0.75, 0.55), 1.0, 0.3, {"Thin Film Thickness": 450.0, "Thin Film IOR": 1.45}, pt_front, (0, 0, 4.0), 512),
}
open(args["out"], 'w', encoding='utf-8').write(json.dumps(out))
"""
    fd_py, py_p = tempfile.mkstemp(prefix="w253_", suffix=".py", dir=ROOT / "tests")
    fd_in, in_p = tempfile.mkstemp(prefix="w253_in_", suffix=".json", dir=ROOT / "tests")
    fd_ex, ex_p = tempfile.mkstemp(prefix="w253_", suffix=".exr", dir=ROOT / "tests")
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
    fd_a, a_p = tempfile.mkstemp(prefix="w253_a_", suffix=".json", dir=ROOT / "tests")
    fd_b, b_p = tempfile.mkstemp(prefix="w253_b_", suffix=".json", dir=ROOT / "tests")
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
        tol_rel = 0.025
        ok = max_rel <= tol_rel
        if ok:
            passed += 1
        results.append({"name": nm, "aether": a, "blender": b, "max_abs": max_abs, "max_rel": max_rel, "tol_rel": tol_rel, "pass": ok})
        print(f"[{'PASS' if ok else 'FAIL'}] {nm}: a={[round(x,5) for x in a]} b={[round(x,5) for x in b]} max_rel={max_rel*100:.3f}%")

    rep = {
        "wave": 253,
        "blender_version": "5.2.2 LTS",
        "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
        "total": len(results),
        "passed": passed,
        "failed": len(results) - passed,
        "tests": results,
    }
    out_file = ROOT / "mapping" / "wave253_parity_report.json"
    out_file.write_text(json.dumps(rep, indent=2), encoding="utf-8")
    print(f"Summary: {passed}/{len(results)} PASS -> {out_file}")
    raise SystemExit(0 if passed == len(results) else 1)


if __name__ == "__main__":
    main()
