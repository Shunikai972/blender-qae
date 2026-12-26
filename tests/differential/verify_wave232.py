"""Wave 232 differential verification: VectorRotate (AXIS_ANGLE/X/Y/Z/EULER_XYZ + Center + Invert),
CombineColor/SeparateColor (HSV/HSL), and MapRange FLOAT_VECTOR (LINEAR/STEPPED/SMOOTHSTEP/SMOOTHERSTEP + Clamp)
vs Blender 5.2.2 LTS."""
import json
import os
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
OUT_JSON = ROOT / "mapping" / "wave232_parity_report.json"

BLENDER_SCRIPT = r"""
import bpy, json, math, mathutils, os, sys
out_path = sys.argv[sys.argv.index("--") + 1]

def setup_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    s = bpy.context.scene
    s.render.engine = 'CYCLES'; s.cycles.device = 'CPU'
    s.cycles.samples = 4; s.cycles.use_adaptive_sampling = False
    s.cycles.use_denoising = False; s.cycles.max_bounces = 1
    s.cycles.pixel_filter_type = 'BOX'; s.cycles.filter_width = 1.0
    s.render.resolution_x = 17; s.render.resolution_y = 17; s.render.resolution_percentage = 100
    s.view_settings.view_transform = 'Raw'; s.view_settings.exposure = 0.0
    s.render.image_settings.media_type = 'IMAGE'; s.render.image_settings.file_format = 'OPEN_EXR'
    s.render.image_settings.color_depth = '32'; s.render.image_settings.exr_codec = 'NONE'
    w = bpy.data.worlds.new("W"); s.world = w; w.use_nodes = True
    bg = w.node_tree.nodes.get("Background")
    bg.inputs[0].default_value = (0.0, 0.0, 0.0, 1.0); bg.inputs[1].default_value = 0.0
    cd = bpy.data.cameras.new("C"); cd.sensor_fit = 'VERTICAL'; cd.angle = math.radians(0.02)
    co = bpy.data.objects.new("C", cd); co.location = (0.0, 0.0, 4.0)
    co.rotation_euler = (mathutils.Vector((0.0, 0.0, 0.0)) - co.location).to_track_quat('-Z', 'Y').to_euler()
    s.collection.objects.link(co); s.camera = co
    m = bpy.data.meshes.new("Patch")
    m.from_pydata([(-2.0, -2.0, 0.0), (2.0, -2.0, 0.0), (2.0, 2.0, 0.0), (-2.0, 2.0, 0.0)], [], [(0, 1, 2, 3)])
    m.update(); o = bpy.data.objects.new("Patch", m); s.collection.objects.link(o)
    mat = bpy.data.materials.new("Mat"); mat.use_nodes = True; nt = mat.node_tree; nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    em = nt.nodes.new("ShaderNodeEmission"); em.inputs[1].default_value = 1.0
    nt.links.new(em.outputs[0], out.inputs[0]); o.data.materials.append(mat)
    sh = nt.nodes.new("ShaderNodeMix"); sh.data_type = 'RGBA'; sh.blend_type = 'ADD'
    sh.clamp_factor = True; sh.clamp_result = False
    sh.inputs["Factor"].default_value = 1.0; sh.inputs["B"].default_value = (4.0, 4.0, 4.0, 1.0)
    nt.links.new(sh.outputs["Result"], em.inputs["Color"])
    return s, nt, sh

def render_center(s):
    tmp = out_path + ".exr"; s.render.filepath = tmp
    bpy.ops.render.render(write_still=True)
    img = bpy.data.images.load(tmp, check_existing=False)
    px = list(img.pixels); w, h = img.size[0], img.size[1]
    bpy.data.images.remove(img); os.remove(tmp)
    i = ((h // 2) * w + (w // 2)) * 4
    return [px[i], px[i + 1], px[i + 2]]

res = {}
vr_specs = [
    ("vrot_axis_angle", 'AXIS_ANGLE', (1.2, -0.5, 0.8), (0.2, 0.1, -0.3), (1.0, 2.0, -0.5), (0.0, 0.0, 0.0), 0.9, False),
    ("vrot_axis_inv", 'AXIS_ANGLE', (1.2, -0.5, 0.8), (0.2, 0.1, -0.3), (1.0, 2.0, -0.5), (0.0, 0.0, 0.0), 0.9, True),
    ("vrot_x", 'X_AXIS', (1.2, -0.5, 0.8), (0.1, -0.2, 0.3), (0.0, 0.0, 0.0), (0.0, 0.0, 0.0), 1.1, False),
    ("vrot_y", 'Y_AXIS', (1.2, -0.5, 0.8), (0.1, -0.2, 0.3), (0.0, 0.0, 0.0), (0.0, 0.0, 0.0), 0.7, False),
    ("vrot_z", 'Z_AXIS', (1.2, -0.5, 0.8), (0.1, -0.2, 0.3), (0.0, 0.0, 0.0), (0.0, 0.0, 0.0), -0.6, False),
    ("vrot_euler", 'EULER_XYZ', (1.2, -0.5, 0.8), (0.2, 0.1, -0.3), (0.0, 0.0, 0.0), (0.4, -0.7, 1.2), 0.0, False),
    ("vrot_euler_inv", 'EULER_XYZ', (1.2, -0.5, 0.8), (0.2, 0.1, -0.3), (0.0, 0.0, 0.0), (0.4, -0.7, 1.2), 0.0, True),
]
for name, rt, v, ctr, ax, eu, ang, inv in vr_specs:
    s, nt, sh = setup_scene()
    vr = nt.nodes.new("ShaderNodeVectorRotate"); vr.rotation_type = rt; vr.invert = inv
    vr.inputs["Vector"].default_value = v; vr.inputs["Center"].default_value = ctr
    if rt == 'EULER_XYZ': vr.inputs["Rotation"].default_value = eu
    else:
        if "Axis" in vr.inputs: vr.inputs["Axis"].default_value = ax
        vr.inputs["Angle"].default_value = ang
    nt.links.new(vr.outputs["Vector"], sh.inputs["A"])
    res[name] = render_center(s)

for name, mode, c in [("comb_hsv", 'HSV', (0.62, 0.75, 0.85)), ("comb_hsl", 'HSL', (0.18, 0.65, 0.45))]:
    s, nt, sh = setup_scene()
    cc = nt.nodes.new("ShaderNodeCombineColor"); cc.mode = mode
    cc.inputs[0].default_value = c[0]; cc.inputs[1].default_value = c[1]; cc.inputs[2].default_value = c[2]
    nt.links.new(cc.outputs["Color"], sh.inputs["A"])
    res[name] = render_center(s)

for name, mode, c in [("sep_hsv", 'HSV', (0.17, 0.82, 0.41, 1.0)), ("sep_hsl", 'HSL', (0.17, 0.82, 0.41, 1.0))]:
    s, nt, sh = setup_scene()
    sc = nt.nodes.new("ShaderNodeSeparateColor"); sc.mode = mode
    sc.inputs["Color"].default_value = c
    cb = nt.nodes.new("ShaderNodeCombineColor"); cb.mode = 'RGB'
    nt.links.new(sc.outputs[0], cb.inputs[0]); nt.links.new(sc.outputs[1], cb.inputs[1]); nt.links.new(sc.outputs[2], cb.inputs[2])
    nt.links.new(cb.outputs["Color"], sh.inputs["A"])
    res[name] = render_center(s)

mr_specs = [
    ("mrv_linear_noclamp", 'LINEAR', False, (1.4, -0.2, 0.5), (0.0, 0.0, 0.0), (1.0, 1.0, 1.0), (0.2, 0.5, -1.0), (1.2, 2.5, 1.0), (4.0, 4.0, 4.0)),
    ("mrv_linear_clamp", 'LINEAR', True, (1.4, -0.2, 0.5), (0.0, 0.0, 0.0), (1.0, 1.0, 1.0), (0.2, 0.5, -1.0), (1.2, 2.5, 1.0), (4.0, 4.0, 4.0)),
    ("mrv_stepped", 'STEPPED', True, (0.23, 0.67, 0.88), (0.0, 0.0, 0.0), (1.0, 1.0, 1.0), (-0.5, 0.0, 1.0), (1.5, 2.0, 3.0), (3.0, 4.0, 5.0)),
    ("mrv_smoothstep", 'SMOOTHSTEP', True, (0.25, 0.7, 1.2), (0.0, 0.0, 0.0), (1.0, 1.0, 1.0), (0.0, 1.0, -1.0), (2.0, 0.0, 1.0), (4.0, 4.0, 4.0)),
    ("mrv_smootherstep", 'SMOOTHERSTEP', True, (0.25, 0.7, 0.45), (0.0, 0.0, 0.0), (1.0, 1.0, 1.0), (0.0, 1.0, -1.0), (2.0, 0.0, 1.0), (4.0, 4.0, 4.0)),
]
for name, it, cl, v, fmn, fmx, tmn, tmx, st in mr_specs:
    s, nt, sh = setup_scene()
    mr = nt.nodes.new("ShaderNodeMapRange"); mr.data_type = 'FLOAT_VECTOR'; mr.interpolation_type = it; mr.clamp = cl
    mr.inputs["Vector"].default_value = v
    mr.inputs["From Min"].default_value = fmn; mr.inputs["From Max"].default_value = fmx
    mr.inputs["To Min"].default_value = tmn; mr.inputs["To Max"].default_value = tmx
    if "Steps" in mr.inputs: mr.inputs["Steps"].default_value = st
    nt.links.new(mr.outputs["Vector"], sh.inputs["A"])
    res[name] = render_center(s)

open(out_path, "w", encoding="utf-8").write(json.dumps(res))
"""

def main():
    tmp_root = ROOT / "tests"; tmp_root.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w232_", dir=tmp_root) as td:
        td_p = pathlib.Path(td)
        ps = td_p / "gen.py"; bl_j = td_p / "bl.json"; ae_j = td_p / "ae.json"
        ps.write_text(BLENDER_SCRIPT, encoding="utf-8")
        subprocess.run([BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(ps), "--", str(bl_j)], check=True)
        bl = json.loads(bl_j.read_text(encoding="utf-8"))
        env = os.environ.copy(); env["TMP"] = env["TEMP"] = str(tmp_root)
        ch = ROOT / "target" / "cargo-home"
        if (ch / "registry").exists(): env["CARGO_HOME"] = str(ch)
        subprocess.run(["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave232_rot_color_range", "--quiet", "--", str(ae_j)], cwd=ROOT, env=env, check=True)
        ae = json.loads(ae_j.read_text(encoding="utf-8"))

    tol = 5e-4
    checks = []
    passed = 0
    for k in bl:
        err = max(abs(ae[k][i] - bl[k][i]) for i in range(3))
        ok = err <= tol
        passed += int(ok)
        checks.append({"name": k, "pass": ok, "max_error": round(err, 6), "tolerance": tol, "aether": [round(x, 6) for x in ae[k]], "blender": [round(x, 6) for x in bl[k]]})
    report = {"wave": 232, "blender_version": "5.2.2 LTS", "passed": passed, "total": len(checks), "failed": len(checks) - passed, "checks": checks}
    OUT_JSON.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(json.dumps(report, indent=2))
    sys.exit(0 if passed == len(checks) else 1)

if __name__ == "__main__":
    main()
