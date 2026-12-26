"""Wave 222 differential verification: MixColor blend modes, MapRange modes,
TexVoronoi Randomness, and ColorRamp HSV/HSL vs Blender 5.2.2 LTS."""
import json
import os
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
OUT_JSON = ROOT / "mapping" / "wave222_parity_report.json"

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
    co = bpy.data.objects.new("C", cd); co.location = (0.27, 0.41, 4.0)
    co.rotation_euler = (mathutils.Vector((0.27, 0.41, 0.0)) - co.location).to_track_quat('-Z', 'Y').to_euler()
    s.collection.objects.link(co); s.camera = co
    m = bpy.data.meshes.new("Patch")
    m.from_pydata([(-2.0, -2.0, 0.0), (2.0, -2.0, 0.0), (2.0, 2.0, 0.0), (-2.0, 2.0, 0.0)], [], [(0, 1, 2, 3)])
    m.update(); o = bpy.data.objects.new("Patch", m); s.collection.objects.link(o)
    mat = bpy.data.materials.new("Mat"); mat.use_nodes = True; nt = mat.node_tree; nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    em = nt.nodes.new("ShaderNodeEmission"); em.inputs[1].default_value = 1.0
    nt.links.new(em.outputs[0], out.inputs[0]); o.data.materials.append(mat)
    tc = nt.nodes.new("ShaderNodeTexCoord")
    return s, nt, tc, em

def render_center(s):
    tmp = out_path + ".exr"; s.render.filepath = tmp
    bpy.ops.render.render(write_still=True)
    img = bpy.data.images.load(tmp, check_existing=False)
    px = list(img.pixels); w, h = img.size[0], img.size[1]
    bpy.data.images.remove(img); os.remove(tmp)
    i = ((h // 2) * w + (w // 2)) * 4
    return [px[i], px[i + 1], px[i + 2]]

a = (0.72, 0.35, 0.62, 1.0)
b = (0.28, 0.84, 0.41, 1.0)
res = {}

for name, btype, fac in [
    ("mix_multiply", 'MULTIPLY', 0.7),
    ("mix_screen", 'SCREEN', 0.7),
    ("mix_overlay", 'OVERLAY', 0.7),
    ("mix_soft_light", 'SOFT_LIGHT', 0.7),
    ("mix_difference", 'DIFFERENCE', 0.7),
    ("mix_color_dodge", 'DODGE', 0.6),
    ("mix_hue", 'HUE', 0.8),
]:
    s, nt, tc, em = setup_scene()
    mx = nt.nodes.new("ShaderNodeMix"); mx.data_type = 'RGBA'; mx.blend_type = btype
    mx.clamp_factor = True; mx.clamp_result = False
    mx.inputs[0].default_value = fac
    mx.inputs[6].default_value = a; mx.inputs[7].default_value = b
    nt.links.new(mx.outputs[2], em.inputs["Color"])
    res[name] = render_center(s)

for name, itype, val in [
    ("map_stepped", 'STEPPED', 0.57),
    ("map_smoothstep", 'SMOOTHSTEP', 0.38),
    ("map_smootherstep", 'SMOOTHERSTEP', 0.61),
]:
    s, nt, tc, em = setup_scene()
    mr = nt.nodes.new("ShaderNodeMapRange"); mr.interpolation_type = itype; mr.clamp = False
    mr.inputs["Value"].default_value = val
    mr.inputs["From Min"].default_value = 0.2; mr.inputs["From Max"].default_value = 0.8
    mr.inputs["To Min"].default_value = 0.1; mr.inputs["To Max"].default_value = 0.9
    if "Steps" in mr.inputs:
        mr.inputs["Steps"].default_value = 4.0
    nt.links.new(mr.outputs["Result"], em.inputs["Color"])
    res[name] = render_center(s)

s, nt, tc, em = setup_scene()
v = nt.nodes.new("ShaderNodeTexVoronoi"); v.voronoi_dimensions = '3D'; v.feature = 'F1'; v.distance = 'EUCLIDEAN'
v.inputs["Scale"].default_value = 3.1; v.inputs["Randomness"].default_value = 0.35
nt.links.new(tc.outputs["Object"], v.inputs["Vector"])
nt.links.new(v.outputs["Distance"], em.inputs["Color"])
res["voronoi_randomness_035"] = render_center(s)

for name, cmode, hmode in [
    ("ramp_hsv_near", 'HSV', 'NEAR'),
    ("ramp_hsv_far", 'HSV', 'FAR'),
    ("ramp_hsl_cw", 'HSL', 'CW'),
    ("ramp_hsl_ccw", 'HSL', 'CCW'),
]:
    s, nt, tc, em = setup_scene()
    r = nt.nodes.new("ShaderNodeValToRGB")
    r.color_ramp.color_mode = cmode; r.color_ramp.hue_interpolation = hmode
    els = r.color_ramp.elements
    els[0].position = 0.0; els[0].color = (0.9, 0.2, 0.15, 1.0)
    els[1].position = 1.0; els[1].color = (0.15, 0.25, 0.9, 1.0)
    r.inputs["Fac"].default_value = 0.42
    nt.links.new(r.outputs["Color"], em.inputs["Color"])
    res[name] = render_center(s)

open(out_path, "w", encoding="utf-8").write(json.dumps(res))
"""

def main():
    tmp_root = ROOT / "tests"; tmp_root.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w222_", dir=tmp_root) as td:
        td_p = pathlib.Path(td)
        ps = td_p / "gen.py"; bl_j = td_p / "bl.json"; ae_j = td_p / "ae.json"
        ps.write_text(BLENDER_SCRIPT, encoding="utf-8")
        subprocess.run([BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(ps), "--", str(bl_j)], check=True)
        bl = json.loads(bl_j.read_text(encoding="utf-8"))
        env = os.environ.copy(); env["TMP"] = env["TEMP"] = str(tmp_root)
        ch = ROOT / "target" / "cargo-home"
        if (ch / "registry").exists(): env["CARGO_HOME"] = str(ch)
        subprocess.run(["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave222_mix_ramp_voronoi", "--quiet", "--", str(ae_j)], cwd=ROOT, env=env, check=True)
        ae = json.loads(ae_j.read_text(encoding="utf-8"))

    checks = []
    passed = 0
    for k in bl:
        tol = 2e-3 if k.startswith("ramp_") else 5e-4
        err = max(abs(ae[k][i] - bl[k][i]) for i in range(3))
        ok = err <= tol
        passed += int(ok)
        checks.append({"name": k, "pass": ok, "max_error": round(err, 6), "tolerance": tol, "aether": [round(x, 6) for x in ae[k]], "blender": [round(x, 6) for x in bl[k]]})
    report = {"wave": 222, "blender_version": "5.2.2 LTS", "passed": passed, "total": len(checks), "failed": len(checks) - passed, "checks": checks}
    OUT_JSON.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(json.dumps(report, indent=2))
    sys.exit(0 if passed == len(checks) else 1)

if __name__ == "__main__":
    main()
