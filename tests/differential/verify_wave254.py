"""Wave 254 differential verification: ShaderNodeRaycast (svm/raycast.h:24-188) vs Blender 5.2.2 LTS Cycles."""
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
    exe = ROOT / "target" / "debug" / "examples" / "wave254_raycast.exe"
    cmd = [str(exe), str(out_path)] if exe.exists() else [
        "cargo", "run", "--offline", "-p", "aether_render", "--features", "vulkan", "--example", "wave254_raycast", "--quiet", "--", str(out_path)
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
sc.render.resolution_x = 8; sc.render.resolution_y = 8
sc.view_settings.view_transform = 'Raw'
sc.render.image_settings.file_format = 'OPEN_EXR'; sc.render.image_settings.color_depth = '32'

def case(dist, only_local, out_sock, remap=False):
    for ob in list(bpy.data.objects): bpy.data.objects.remove(ob, do_unlink=True)
    w = sc.world; w.use_nodes = True; nt = w.node_tree; nt.nodes.clear()
    wo = nt.nodes.new('ShaderNodeOutputWorld'); bg = nt.nodes.new('ShaderNodeBackground')
    bg.inputs['Strength'].default_value = 0.0
    nt.links.new(bg.outputs['Background'], wo.inputs['Surface'])
    bpy.ops.mesh.primitive_plane_add(size=10.0, location=(0, 0, 0))
    src = bpy.context.object
    bpy.ops.mesh.primitive_plane_add(size=10.0, location=(0, 0, 2.0), rotation=(math.radians(20.0), 0, 0))
    blk = bpy.context.object
    bm = bpy.data.materials.new("blk"); bm.use_nodes = True; bnt = bm.node_tree; bnt.nodes.clear()
    bo = bnt.nodes.new('ShaderNodeOutputMaterial'); be = bnt.nodes.new('ShaderNodeEmission')
    be.inputs['Strength'].default_value = 0.0
    bnt.links.new(be.outputs['Emission'], bo.inputs['Surface'])
    blk.data.materials.append(bm)

    sm = bpy.data.materials.new("src"); sm.use_nodes = True; snt = sm.node_tree; snt.nodes.clear()
    so = snt.nodes.new('ShaderNodeOutputMaterial'); se = snt.nodes.new('ShaderNodeEmission')
    rc = snt.nodes.new('ShaderNodeRaycast')
    rc.only_local = only_local
    rc.inputs['Length'].default_value = dist
    rc.inputs['Direction'].default_value = (0.0, 0.0, 1.0)
    if remap:
        mr = snt.nodes.new('ShaderNodeMapRange'); mr.data_type = 'FLOAT_VECTOR'
        mr.inputs['From Min'].default_value = (-1.0, -1.0, -1.0)
        mr.inputs['From Max'].default_value = (1.0, 1.0, 1.0)
        mr.inputs['To Min'].default_value = (0.0, 0.0, 0.0)
        mr.inputs['To Max'].default_value = (1.0, 1.0, 1.0)
        snt.links.new(rc.outputs[out_sock], mr.inputs['Vector'])
        snt.links.new(mr.outputs['Vector'], se.inputs['Color'])
    else:
        snt.links.new(rc.outputs[out_sock], se.inputs['Color'])
    snt.links.new(se.outputs['Emission'], so.inputs['Surface'])
    src.data.materials.append(sm)

    bpy.ops.object.camera_add(location=(0.3, 0.15, 1.0))
    cam = bpy.context.object; cam.data.angle = math.radians(0.5)
    cam.rotation_euler = (Vector((0.3, 0.15, 0.0)) - Vector((0.3, 0.15, 1.0))).to_track_quat('-Z', 'Y').to_euler()
    sc.camera = cam
    sc.cycles.samples = 16; sc.render.filepath = args["exr"]
    bpy.ops.render.render(write_still=True)
    im = bpy.data.images.load(args["exr"], check_existing=False)
    px = list(im.pixels); n = len(px) // 4
    s = [sum(px[k*4+c] for k in range(n))/n for c in range(3)]
    bpy.data.images.remove(im)
    return s

out = {
    "raycast_is_hit": case(5.0, False, "Is Hit"),
    "raycast_is_self_hit_ext": case(5.0, False, "Self Hit"),
    "raycast_miss_returns_dist": case(1.2, False, "Hit Distance"),
    "raycast_only_local_miss": case(5.0, True, "Is Hit"),
    "raycast_hit_distance": case(5.0, False, "Hit Distance"),
    "raycast_hit_position": case(5.0, False, "Hit Position"),
    "raycast_hit_normal": case(5.0, False, "Hit Normal", True),
}
open(args["out"], 'w', encoding='utf-8').write(json.dumps(out))
"""
    fd_py, py_p = tempfile.mkstemp(prefix="w254_", suffix=".py", dir=ROOT / "tests")
    fd_in, in_p = tempfile.mkstemp(prefix="w254_in_", suffix=".json", dir=ROOT / "tests")
    fd_ex, ex_p = tempfile.mkstemp(prefix="w254_", suffix=".exr", dir=ROOT / "tests")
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
    fd_a, a_p = tempfile.mkstemp(prefix="w254_a_", suffix=".json", dir=ROOT / "tests")
    fd_b, b_p = tempfile.mkstemp(prefix="w254_b_", suffix=".json", dir=ROOT / "tests")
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
        tol = 5e-3
        ok = max_abs <= tol
        if ok:
            passed += 1
        results.append({"name": nm, "aether": a, "blender": b, "max_abs": max_abs, "tol": tol, "pass": ok})
        print(f"[{'PASS' if ok else 'FAIL'}] {nm}: a={[round(x,6) for x in a]} b={[round(x,6) for x in b]} max_abs={max_abs:.6f}")

    rep = {
        "wave": 254,
        "blender_version": "5.2.2 LTS",
        "blender_commit": "d13f752e3b9c4f8c261cda552b1021f8bcc0382c",
        "total": len(results),
        "passed": passed,
        "failed": len(results) - passed,
        "tests": results,
    }
    out_file = ROOT / "mapping" / "wave254_parity_report.json"
    out_file.write_text(json.dumps(rep, indent=2), encoding="utf-8")
    print(f"Summary: {passed}/{len(results)} PASS -> {out_file}")
    raise SystemExit(0 if passed == len(results) else 1)


if __name__ == "__main__":
    main()
