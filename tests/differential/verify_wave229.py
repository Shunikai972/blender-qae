"""Wave 229 differential verification: fractal TexVoronoi 1D/2D/4D (F1/F2/DTE)
and fractal TexVoronoi 3D Color/Position outputs vs Blender 5.2.2 LTS."""
import json
import os
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
OUT_JSON = ROOT / "mapping" / "wave229_parity_report.json"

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
specs = [
    ("vfrac_1d_f1_norm", '1D', 'F1', 2.3, 1.37, 2.5, 0.55, 2.1, 0.8, True, "Distance", None),
    ("vfrac_1d_dte_norm", '1D', 'DISTANCE_TO_EDGE', 2.3, 1.37, 2.5, 0.55, 2.1, 0.85, True, "Distance", None),
    ("vfrac_2d_f1_norm", '2D', 'F1', 2.3, 0.0, 2.5, 0.55, 2.1, 0.75, True, "Distance", None),
    ("vfrac_2d_f2_raw", '2D', 'F2', 2.3, 0.0, 2.5, 0.55, 2.1, 0.9, False, "Distance", None),
    ("vfrac_2d_dte_norm", '2D', 'DISTANCE_TO_EDGE', 2.3, 0.0, 2.5, 0.55, 2.1, 0.8, True, "Distance", None),
    ("vfrac_4d_f1_norm", '4D', 'F1', 1.9, 0.73, 1.5, 0.55, 2.1, 0.85, True, "Distance", None),
    ("vfrac_4d_dte_norm", '4D', 'DISTANCE_TO_EDGE', 1.9, 0.73, 1.5, 0.55, 2.1, 0.8, True, "Distance", None),
    ("vfrac_3d_color_norm", '3D', 'F1', 2.3, 0.0, 2.5, 0.55, 2.1, 0.8, True, "Color", None),
    ("vfrac_3d_pos_f2", '3D', 'F2', 2.3, 0.0, 2.5, 0.55, 2.1, 0.8, False, "Position", (1.2, 1.3, 1.4)),
]
for name, dim, feat, scale, w_val, det, rgh, lac, rnd, norm, out_sock, off in specs:
    s, nt, tc, em = setup_scene()
    v = nt.nodes.new("ShaderNodeTexVoronoi")
    v.voronoi_dimensions = dim; v.feature = feat; v.distance = 'EUCLIDEAN'
    v.normalize = norm
    v.inputs["Scale"].default_value = scale
    v.inputs["Detail"].default_value = det; v.inputs["Roughness"].default_value = rgh
    v.inputs["Lacunarity"].default_value = lac; v.inputs["Randomness"].default_value = rnd
    if "W" in v.inputs: v.inputs["W"].default_value = w_val
    if "Vector" in v.inputs:
        if off is not None:
            mp = nt.nodes.new("ShaderNodeMapping"); mp.inputs["Location"].default_value = off
            nt.links.new(tc.outputs["Object"], mp.inputs["Vector"])
            nt.links.new(mp.outputs["Vector"], v.inputs["Vector"])
        else:
            nt.links.new(tc.outputs["Object"], v.inputs["Vector"])
    nt.links.new(v.outputs[out_sock], em.inputs["Color"])
    res[name] = render_center(s)

open(out_path, "w", encoding="utf-8").write(json.dumps(res))
"""

def main():
    tmp_root = ROOT / "tests"; tmp_root.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w229_", dir=tmp_root) as td:
        td_p = pathlib.Path(td)
        ps = td_p / "gen.py"; bl_j = td_p / "bl.json"; ae_j = td_p / "ae.json"
        ps.write_text(BLENDER_SCRIPT, encoding="utf-8")
        subprocess.run([BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(ps), "--", str(bl_j)], check=True)
        bl = json.loads(bl_j.read_text(encoding="utf-8"))
        env = os.environ.copy(); env["TMP"] = env["TEMP"] = str(tmp_root)
        ch = ROOT / "target" / "cargo-home"
        if (ch / "registry").exists(): env["CARGO_HOME"] = str(ch)
        subprocess.run(["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave229_voronoi_fractal_dims", "--quiet", "--", str(ae_j)], cwd=ROOT, env=env, check=True)
        ae = json.loads(ae_j.read_text(encoding="utf-8"))

    tol = 5e-4
    checks = []
    passed = 0
    for k in bl:
        err = max(abs(ae[k][i] - bl[k][i]) for i in range(3))
        ok = err <= tol
        passed += int(ok)
        checks.append({"name": k, "pass": ok, "max_error": round(err, 6), "tolerance": tol, "aether": [round(x, 6) for x in ae[k]], "blender": [round(x, 6) for x in bl[k]]})
    report = {"wave": 229, "blender_version": "5.2.2 LTS", "passed": passed, "total": len(checks), "failed": len(checks) - passed, "checks": checks}
    OUT_JSON.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(json.dumps(report, indent=2))
    sys.exit(0 if passed == len(checks) else 1)

if __name__ == "__main__":
    main()
