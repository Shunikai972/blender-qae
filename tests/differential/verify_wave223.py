"""Wave 223 differential verification: TexNoise 1D/2D/unnormalized,
TexVoronoi 2D F1/F2/Randomness, and TexGradient QUADRATIC/DIAGONAL/QUADRATIC_SPHERE
vs Blender 5.2.2 LTS."""
import json
import os
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
OUT_JSON = ROOT / "mapping" / "wave223_parity_report.json"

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

res = {}

for name, dim, norm, w_val, shift in [
    ("noise_1d_fbm", '1D', True, 1.37, None),
    ("noise_2d_fbm", '2D', True, 0.0, None),
    ("noise_3d_unnormalized", '3D', False, 0.0, 2.0),
]:
    s, nt, tc, em = setup_scene()
    n = nt.nodes.new("ShaderNodeTexNoise"); n.noise_dimensions = dim; n.normalize = norm
    if "W" in n.inputs: n.inputs["W"].default_value = w_val
    n.inputs["Scale"].default_value = 2.0; n.inputs["Detail"].default_value = 2.5
    n.inputs["Roughness"].default_value = 0.55; n.inputs["Lacunarity"].default_value = 2.1
    if "Vector" in n.inputs: nt.links.new(tc.outputs["Object"], n.inputs["Vector"])
    if shift is not None:
        m = nt.nodes.new("ShaderNodeMath"); m.operation = 'ADD'; m.inputs[1].default_value = shift
        nt.links.new(n.outputs["Fac"], m.inputs[0])
        nt.links.new(m.outputs["Value"], em.inputs["Color"])
    else:
        nt.links.new(n.outputs["Fac"], em.inputs["Color"])
    res[name] = render_center(s)

for name, feat, rnd in [("voronoi_2d_f1", 'F1', 0.7), ("voronoi_2d_f2", 'F2', 1.0)]:
    s, nt, tc, em = setup_scene()
    v = nt.nodes.new("ShaderNodeTexVoronoi"); v.voronoi_dimensions = '2D'; v.feature = feat; v.distance = 'EUCLIDEAN'
    v.inputs["Scale"].default_value = 3.1; v.inputs["Randomness"].default_value = rnd
    nt.links.new(tc.outputs["Object"], v.inputs["Vector"])
    nt.links.new(v.outputs["Distance"], em.inputs["Color"])
    res[name] = render_center(s)

for name, gtype in [
    ("gradient_quadratic", 'QUADRATIC'),
    ("gradient_diagonal", 'DIAGONAL'),
    ("gradient_quadratic_sphere", 'QUADRATIC_SPHERE'),
]:
    s, nt, tc, em = setup_scene()
    g = nt.nodes.new("ShaderNodeTexGradient"); g.gradient_type = gtype
    nt.links.new(tc.outputs["Object"], g.inputs["Vector"])
    nt.links.new(g.outputs["Fac"], em.inputs["Color"])
    res[name] = render_center(s)

open(out_path, "w", encoding="utf-8").write(json.dumps(res))
"""

def main():
    tmp_root = ROOT / "tests"; tmp_root.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w223_", dir=tmp_root) as td:
        td_p = pathlib.Path(td)
        ps = td_p / "gen.py"; bl_j = td_p / "bl.json"; ae_j = td_p / "ae.json"
        ps.write_text(BLENDER_SCRIPT, encoding="utf-8")
        subprocess.run([BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(ps), "--", str(bl_j)], check=True)
        bl = json.loads(bl_j.read_text(encoding="utf-8"))
        env = os.environ.copy(); env["TMP"] = env["TEMP"] = str(tmp_root)
        ch = ROOT / "target" / "cargo-home"
        if (ch / "registry").exists(): env["CARGO_HOME"] = str(ch)
        subprocess.run(["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave223_dims_and_gradients", "--quiet", "--", str(ae_j)], cwd=ROOT, env=env, check=True)
        ae = json.loads(ae_j.read_text(encoding="utf-8"))

    tol = 5e-4
    checks = []
    passed = 0
    for k in bl:
        err = max(abs(ae[k][i] - bl[k][i]) for i in range(3))
        ok = err <= tol
        passed += int(ok)
        checks.append({"name": k, "pass": ok, "max_error": round(err, 6), "tolerance": tol, "aether": [round(x, 6) for x in ae[k]], "blender": [round(x, 6) for x in bl[k]]})
    report = {"wave": 223, "blender_version": "5.2.2 LTS", "passed": passed, "total": len(checks), "failed": len(checks) - passed, "checks": checks}
    OUT_JSON.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(json.dumps(report, indent=2))
    sys.exit(0 if passed == len(checks) else 1)

if __name__ == "__main__":
    main()
