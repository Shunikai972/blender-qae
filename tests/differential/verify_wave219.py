"""Wave 219 differential verification: TexVoronoi Position & N-Sphere Radius,
ColorRamp B_SPLINE/CARDINAL, and TexNoise 4D / MULTIFRACTAL / RIDGED / HYBRID / HETERO_TERRAIN
vs Blender 5.2.2 LTS."""
import json
import os
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
OUT_JSON = ROOT / "mapping" / "wave219_parity_report.json"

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

def make_ramp(interp, fac):
    s, nt, tc, em = setup_scene()
    r = nt.nodes.new("ShaderNodeValToRGB")
    r.color_ramp.color_mode = 'RGB'
    r.color_ramp.interpolation = interp
    els = r.color_ramp.elements
    els[0].position = 0.0; els[0].color = (0.1, 0.2, 0.8, 1.0)
    els[1].position = 1.0; els[1].color = (0.95, 0.85, 0.15, 1.0)
    e1 = els.new(0.3); e1.color = (0.9, 0.2, 0.1, 1.0)
    e2 = els.new(0.7); e2.color = (0.2, 0.9, 0.3, 1.0)
    r.inputs["Fac"].default_value = fac
    nt.links.new(r.outputs["Color"], em.inputs["Color"])
    return render_center(s)

def make_noise(ntype, detail, rough, lac, offset=0.0, gain=1.0, dim='3D', w_val=0.0):
    s, nt, tc, em = setup_scene()
    n = nt.nodes.new("ShaderNodeTexNoise")
    n.noise_dimensions = dim
    n.noise_type = ntype
    n.normalize = True
    if "W" in n.inputs:
        n.inputs["W"].default_value = w_val
    n.inputs["Scale"].default_value = 2.0
    n.inputs["Detail"].default_value = detail
    n.inputs["Roughness"].default_value = rough
    n.inputs["Lacunarity"].default_value = lac
    if "Offset" in n.inputs:
        n.inputs["Offset"].default_value = offset
    if "Gain" in n.inputs:
        n.inputs["Gain"].default_value = gain
    nt.links.new(tc.outputs["Object"], n.inputs["Vector"])
    nt.links.new(n.outputs["Fac"], em.inputs["Color"])
    return render_center(s)

res = {}

s, nt, tc, em = setup_scene()
v = nt.nodes.new("ShaderNodeTexVoronoi"); v.voronoi_dimensions = '3D'; v.feature = 'F1'; v.distance = 'EUCLIDEAN'
v.inputs["Scale"].default_value = 2.3; v.inputs["Randomness"].default_value = 1.0
add_sh = nt.nodes.new("ShaderNodeVectorMath"); add_sh.operation = 'ADD'
add_sh.inputs[1].default_value = (0.5, 0.5, 0.5)
nt.links.new(tc.outputs["Object"], v.inputs["Vector"])
nt.links.new(v.outputs["Position"], add_sh.inputs[0])
nt.links.new(add_sh.outputs["Vector"], em.inputs["Color"])
res["voronoi_position_f1"] = render_center(s)

s, nt, tc, em = setup_scene()
v = nt.nodes.new("ShaderNodeTexVoronoi"); v.voronoi_dimensions = '3D'; v.feature = 'N_SPHERE_RADIUS'; v.distance = 'EUCLIDEAN'
v.inputs["Scale"].default_value = 2.3; v.inputs["Randomness"].default_value = 1.0
nt.links.new(tc.outputs["Object"], v.inputs["Vector"])
nt.links.new(v.outputs["Radius"], em.inputs["Color"])
res["voronoi_n_sphere_radius"] = render_center(s)

res["ramp_bspline_mid"] = make_ramp('B_SPLINE', 0.46)
res["ramp_cardinal_mid"] = make_ramp('CARDINAL', 0.46)
res["ramp_bspline_edge"] = make_ramp('B_SPLINE', 0.12)
res["noise_4d_fbm"] = make_noise('FBM', 2.5, 0.55, 2.1, dim='4D', w_val=1.37)
res["noise_multifractal"] = make_noise('MULTIFRACTAL', 2.5, 0.55, 2.1)
res["noise_ridged_multifractal"] = make_noise('RIDGED_MULTIFRACTAL', 3.0, 0.5, 2.0, offset=1.0, gain=2.0)
res["noise_hybrid_multifractal"] = make_noise('HYBRID_MULTIFRACTAL', 2.5, 0.5, 2.0, offset=0.25, gain=2.0)
res["noise_hetero_terrain"] = make_noise('HETERO_TERRAIN', 2.5, 0.5, 2.0, offset=1.0)

open(out_path, "w", encoding="utf-8").write(json.dumps(res))
"""

def main():
    tmp_root = ROOT / "tests"; tmp_root.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w219_", dir=tmp_root) as td:
        td_p = pathlib.Path(td)
        ps = td_p / "gen.py"; bl_j = td_p / "bl.json"; ae_j = td_p / "ae.json"
        ps.write_text(BLENDER_SCRIPT, encoding="utf-8")
        subprocess.run([BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(ps), "--", str(bl_j)], check=True)
        bl = json.loads(bl_j.read_text(encoding="utf-8"))
        env = os.environ.copy(); env["TMP"] = env["TEMP"] = str(tmp_root)
        ch = ROOT / "target" / "cargo-home"
        if (ch / "registry").exists(): env["CARGO_HOME"] = str(ch)
        subprocess.run(["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave219_advanced_procedural", "--quiet", "--", str(ae_j)], cwd=ROOT, env=env, check=True)
        ae = json.loads(ae_j.read_text(encoding="utf-8"))

    # Note: Blender bakes ColorRamp B_SPLINE/CARDINAL to a 256-entry LUT (CM_TABLE=256),
    # while AETHER evaluates analytically; 2e-3 covers LUT quantization cleanly, others use 5e-4.
    checks = []
    passed = 0
    for k in bl:
        tol = 2e-3 if k.startswith("ramp_") else 5e-4
        err = max(abs(ae[k][i] - bl[k][i]) for i in range(3))
        ok = err <= tol
        passed += int(ok)
        checks.append({"name": k, "pass": ok, "max_error": round(err, 6), "tolerance": tol, "aether": [round(x, 6) for x in ae[k]], "blender": [round(x, 6) for x in bl[k]]})
    report = {"wave": 219, "blender_version": "5.2.2 LTS", "passed": passed, "total": len(checks), "failed": len(checks) - passed, "checks": checks}
    OUT_JSON.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(json.dumps(report, indent=2))
    sys.exit(0 if passed == len(checks) else 1)

if __name__ == "__main__":
    main()
