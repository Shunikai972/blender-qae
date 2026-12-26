"""Wave 225 differential verification: TexGabor 3D + Phase/Intensity,
TexVoronoi 2D Color/Position, and TexWave BANDS Y/DIAGONAL & RINGS Z/SPHERICAL
vs Blender 5.2.2 LTS."""
import json
import os
import pathlib
import subprocess
import sys
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
OUT_JSON = ROOT / "mapping" / "wave225_parity_report.json"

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

for name, gtype, aniso, ori2, ori3, sock in [
    ("gabor_2d_phase", '2D', 0.6, 0.78539816, None, "Phase"),
    ("gabor_2d_intensity", '2D', 0.6, 0.78539816, None, "Intensity"),
    ("gabor_3d_value", '3D', 0.7, 0.0, (0.3, 0.7, 0.64807407), "Value"),
    ("gabor_3d_phase", '3D', 0.7, 0.0, (0.3, 0.7, 0.64807407), "Phase"),
    ("gabor_3d_intensity", '3D', 0.7, 0.0, (0.3, 0.7, 0.64807407), "Intensity"),
]:
    s, nt, tc, em = setup_scene()
    gb = nt.nodes.new("ShaderNodeTexGabor"); gb.gabor_type = gtype
    gb.inputs["Scale"].default_value = 2.5; gb.inputs["Frequency"].default_value = 2.0
    gb.inputs["Anisotropy"].default_value = aniso
    if gtype == '2D':
        gb.inputs["Orientation"].default_value = ori2
    else:
        for ip in gb.inputs:
            if ip.name == "Orientation" and ip.type == 'VECTOR':
                ip.default_value = ori3
    nt.links.new(tc.outputs["Object"], gb.inputs["Vector"])
    nt.links.new(gb.outputs[sock], em.inputs["Color"])
    res[name] = render_center(s)

for name, sock in [("voronoi_2d_color", "Color"), ("voronoi_2d_position", "Position")]:
    s, nt, tc, em = setup_scene()
    v = nt.nodes.new("ShaderNodeTexVoronoi"); v.voronoi_dimensions = '2D'; v.feature = 'F1'; v.distance = 'EUCLIDEAN'
    v.inputs["Scale"].default_value = 3.1; v.inputs["Randomness"].default_value = 1.0
    nt.links.new(tc.outputs["Object"], v.inputs["Vector"])
    nt.links.new(v.outputs[sock], em.inputs["Color"])
    res[name] = render_center(s)

for name, wt, bd, rd, pr in [
    ("wave_bands_y", 'BANDS', 'Y', 'SPHERICAL', 'SIN'),
    ("wave_bands_diagonal", 'BANDS', 'DIAGONAL', 'SPHERICAL', 'SAW'),
    ("wave_rings_z", 'RINGS', 'X', 'Z', 'TRI'),
    ("wave_rings_spherical", 'RINGS', 'X', 'SPHERICAL', 'SIN'),
]:
    s, nt, tc, em = setup_scene()
    wv = nt.nodes.new("ShaderNodeTexWave")
    wv.wave_type = wt; wv.bands_direction = bd; wv.rings_direction = rd; wv.wave_profile = pr
    wv.inputs["Scale"].default_value = 1.5; wv.inputs["Distortion"].default_value = 0.0
    nt.links.new(tc.outputs["Object"], wv.inputs["Vector"])
    nt.links.new(wv.outputs["Fac"], em.inputs["Color"])
    res[name] = render_center(s)

open(out_path, "w", encoding="utf-8").write(json.dumps(res))
"""

def main():
    tmp_root = ROOT / "tests"; tmp_root.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w225_", dir=tmp_root) as td:
        td_p = pathlib.Path(td)
        ps = td_p / "gen.py"; bl_j = td_p / "bl.json"; ae_j = td_p / "ae.json"
        ps.write_text(BLENDER_SCRIPT, encoding="utf-8")
        subprocess.run([BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", str(ps), "--", str(bl_j)], check=True)
        bl = json.loads(bl_j.read_text(encoding="utf-8"))
        env = os.environ.copy(); env["TMP"] = env["TEMP"] = str(tmp_root)
        ch = ROOT / "target" / "cargo-home"
        if (ch / "registry").exists(): env["CARGO_HOME"] = str(ch)
        subprocess.run(["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave225_gabor3d_v2d_wave", "--quiet", "--", str(ae_j)], cwd=ROOT, env=env, check=True)
        ae = json.loads(ae_j.read_text(encoding="utf-8"))

    tol = 5e-4
    checks = []
    passed = 0
    for k in bl:
        err = max(abs(ae[k][i] - bl[k][i]) for i in range(3))
        ok = err <= tol
        passed += int(ok)
        checks.append({"name": k, "pass": ok, "max_error": round(err, 6), "tolerance": tol, "aether": [round(x, 6) for x in ae[k]], "blender": [round(x, 6) for x in bl[k]]})
    report = {"wave": 225, "blender_version": "5.2.2 LTS", "passed": passed, "total": len(checks), "failed": len(checks) - passed, "checks": checks}
    OUT_JSON.write_text(json.dumps(report, indent=2), encoding="utf-8")
    print(json.dumps(report, indent=2))
    sys.exit(0 if passed == len(checks) else 1)

if __name__ == "__main__":
    main()
