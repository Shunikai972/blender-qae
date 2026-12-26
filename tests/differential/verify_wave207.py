"""Wave 207 differential verification: 5 exact Cycles procedural generators vs Blender 5.2.2 LTS (OpenEXR 32-bit)."""
import json
import os
import pathlib
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
OUT_JSON = ROOT / "mapping" / "wave207_parity_report.json"

BLENDER_SCRIPT = r"""
import bpy, json, math, mathutils, os, sys
out_path = sys.argv[sys.argv.index("--") + 1]

def setup_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    s = bpy.context.scene
    s.render.engine = 'CYCLES'
    s.cycles.device = 'CPU'
    s.cycles.samples = 4
    s.cycles.use_adaptive_sampling = False
    s.cycles.use_denoising = False
    s.cycles.max_bounces = 1
    s.cycles.pixel_filter_type = 'BOX'
    s.cycles.filter_width = 1.0
    s.render.resolution_x = 17
    s.render.resolution_y = 17
    s.render.resolution_percentage = 100
    s.view_settings.view_transform = 'Raw'
    s.view_settings.exposure = 0.0
    s.render.image_settings.media_type = 'IMAGE'
    s.render.image_settings.file_format = 'OPEN_EXR'
    s.render.image_settings.color_depth = '32'
    s.render.image_settings.exr_codec = 'NONE'
    w = bpy.data.worlds.new("W")
    s.world = w
    w.use_nodes = True
    bg = w.node_tree.nodes.get("Background")
    bg.inputs[0].default_value = (0.0, 0.0, 0.0, 1.0)
    bg.inputs[1].default_value = 0.0
    cd = bpy.data.cameras.new("C")
    cd.sensor_fit = 'VERTICAL'
    cd.angle = math.radians(0.02)
    co = bpy.data.objects.new("C", cd)
    co.location = (0.27, 0.41, 4.0)
    co.rotation_euler = (mathutils.Vector((0.27, 0.41, 0.0)) - co.location).to_track_quat('-Z', 'Y').to_euler()
    s.collection.objects.link(co)
    s.camera = co
    m = bpy.data.meshes.new("Patch")
    m.from_pydata([(-2.0, -2.0, 0.0), (2.0, -2.0, 0.0), (2.0, 2.0, 0.0), (-2.0, 2.0, 0.0)], [], [(0, 1, 2, 3)])
    m.update()
    o = bpy.data.objects.new("Patch", m)
    s.collection.objects.link(o)
    mat = bpy.data.materials.new("Mat")
    mat.use_nodes = True
    nt = mat.node_tree
    nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    em = nt.nodes.new("ShaderNodeEmission")
    em.inputs[1].default_value = 1.0
    nt.links.new(em.outputs[0], out.inputs[0])
    o.data.materials.append(mat)
    tc = nt.nodes.new("ShaderNodeTexCoord")
    return s, nt, tc, em

def render_center(s):
    tmp = out_path + ".exr"
    s.render.filepath = tmp
    bpy.ops.render.render(write_still=True)
    img = bpy.data.images.load(tmp, check_existing=False)
    px = list(img.pixels)
    w, h = img.size[0], img.size[1]
    bpy.data.images.remove(img)
    os.remove(tmp)
    i = ((h // 2) * w + (w // 2)) * 4
    return [px[i], px[i + 1], px[i + 2]]

res = {}

# 1. TexNoise (3D FBM, detail=2.0, roughness=0.5, lacunarity=2.0, normalize=True)
s, nt, tc, em = setup_scene()
n = nt.nodes.new("ShaderNodeTexNoise")
n.noise_dimensions = '3D'
n.inputs["Scale"].default_value = 3.0
n.inputs["Detail"].default_value = 2.0
n.inputs["Roughness"].default_value = 0.5
n.inputs["Lacunarity"].default_value = 2.0
n.normalize = True
nt.links.new(tc.outputs["Object"], n.inputs["Vector"])
nt.links.new(n.outputs["Fac"], em.inputs["Color"])
res["tex_noise"] = render_center(s)

# 2. TexWave distorted (BANDS X SIN, distortion=4.0, detail=2.0, dscale=1.0, droughness=0.5)
s, nt, tc, em = setup_scene()
n = nt.nodes.new("ShaderNodeTexWave")
n.wave_type = 'BANDS'
n.bands_direction = 'X'
n.wave_profile = 'SIN'
n.inputs["Scale"].default_value = 1.5
n.inputs["Distortion"].default_value = 4.0
n.inputs["Detail"].default_value = 2.0
n.inputs["Detail Scale"].default_value = 1.0
n.inputs["Detail Roughness"].default_value = 0.5
nt.links.new(tc.outputs["Object"], n.inputs["Vector"])
nt.links.new(n.outputs["Fac"], em.inputs["Color"])
res["tex_wave_distorted"] = render_center(s)

# 3. TexVoronoi F1 3D Euclidean
s, nt, tc, em = setup_scene()
n = nt.nodes.new("ShaderNodeTexVoronoi")
n.voronoi_dimensions = '3D'
n.feature = 'F1'
n.distance = 'EUCLIDEAN'
n.inputs["Scale"].default_value = 4.0
n.inputs["Randomness"].default_value = 1.0
nt.links.new(tc.outputs["Object"], n.inputs["Vector"])
nt.links.new(n.outputs["Distance"], em.inputs["Color"])
res["tex_voronoi_f1"] = render_center(s)

# 4. TexWhiteNoise 3D (exact dyadic vector avoids ray-intersection ULP hash avalanche)
s, nt, tc, em = setup_scene()
xyz = nt.nodes.new("ShaderNodeCombineXYZ")
xyz.inputs[0].default_value = 0.25
xyz.inputs[1].default_value = 0.5
xyz.inputs[2].default_value = 0.75
n = nt.nodes.new("ShaderNodeTexWhiteNoise")
n.noise_dimensions = '3D'
nt.links.new(xyz.outputs[0], n.inputs["Vector"])
nt.links.new(n.outputs["Value"], em.inputs["Color"])
res["tex_white_noise"] = render_center(s)

# 5. TexGabor 2D (freq=2.0, anisotropy=1.0, orientation=0.4)
s, nt, tc, em = setup_scene()
n = nt.nodes.new("ShaderNodeTexGabor")
n.gabor_type = '2D'
n.inputs["Scale"].default_value = 3.0
n.inputs["Frequency"].default_value = 2.0
n.inputs["Anisotropy"].default_value = 1.0
n.inputs["Orientation"].default_value = 0.4
nt.links.new(tc.outputs["Object"], n.inputs["Vector"])
nt.links.new(n.outputs["Value"], em.inputs["Color"])
res["tex_gabor_2d"] = render_center(s)

with open(out_path, "w", encoding="utf-8") as f:
    json.dump({"blender_version": bpy.app.version_string, "values": res}, f, indent=2)
"""


def main():
    env = os.environ.copy()
    env["TEMP"] = env["TMP"] = str(ROOT / "tests")
    env["PYTHONDONTWRITEBYTECODE"] = "1"
    env["PYTHONUTF8"] = "1"
    with tempfile.TemporaryDirectory(dir=str(ROOT / "tests")) as td:
        ae_json = os.path.join(td, "ae.json")
        bl_py = os.path.join(td, "bl.py")
        bl_json = os.path.join(td, "bl.json")
        with open(bl_py, "w", encoding="utf-8") as f:
            f.write(BLENDER_SCRIPT)
        ae = subprocess.run(
            ["cargo", "run", "--quiet", "-p", "aether_render", "--all-features",
             "--example", "wave207_cycles_noise_suite", "--", ae_json],
            cwd=str(ROOT), env=env, capture_output=True, text=True,
        )
        if ae.returncode != 0:
            raise RuntimeError(f"Aether failed ({ae.returncode}): {ae.stderr}\n{ae.stdout}")
        bl = subprocess.run(
            [BLENDER, "--background", "--factory-startup", "--python-exit-code", "1",
             "--python", bl_py, "--", bl_json],
            cwd=str(ROOT), env=env, capture_output=True, text=True,
        )
        if bl.returncode != 0:
            raise RuntimeError(f"Blender failed ({bl.returncode}): {bl.stderr}\n{bl.stdout}")
        with open(ae_json, "r", encoding="utf-8") as f:
            ae_d = json.load(f)
        with open(bl_json, "r", encoding="utf-8") as f:
            bl_d = json.load(f)

    tol = 5e-4
    checks = []
    for k, a in ae_d.items():
        b = bl_d["values"][k]
        err = max(abs(a[i] - b[i]) for i in range(3))
        checks.append({
            "name": k,
            "pass": err <= tol,
            "max_error": round(err, 6),
            "tolerance": tol,
            "aether": [round(v, 6) for v in a],
            "blender": [round(v, 6) for v in b],
        })
    passed = sum(1 for c in checks if c["pass"])
    report = {
        "wave": 207,
        "blender_version": bl_d["blender_version"],
        "passed": passed,
        "total": len(checks),
        "failed": len(checks) - passed,
        "checks": checks,
    }
    with open(OUT_JSON, "w", encoding="utf-8") as f:
        json.dump(report, f, indent=2)
    print(f"Wave 207: {passed}/{len(checks)} PASS")
    for c in checks:
        print(f"  [{'PASS' if c['pass'] else 'FAIL'}] {c['name']}: max_err={c['max_error']} (tol={c['tolerance']}) ae={c['aether']} bl={c['blender']}")
    if passed != len(checks):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
