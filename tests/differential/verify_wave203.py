"""Wave 203 differential verification: Principled Hair BSDF (Huang 2022) vs Blender 5.2.2 LTS Cycles."""
import json
import os
import pathlib
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"
OUT_JSON = ROOT / "mapping" / "wave203_parity_report.json"

BLENDER_SCRIPT = r"""
import bpy, json, math, os, sys
out_path = sys.argv[sys.argv.index("--") + 1]

def setup_scene():
    bpy.ops.wm.read_factory_settings(use_empty=True)
    s = bpy.context.scene
    s.render.engine = 'CYCLES'
    s.cycles.device = 'CPU'
    s.cycles.samples = 128
    s.cycles.use_adaptive_sampling = False
    s.cycles.use_denoising = False
    s.cycles.max_bounces = 2
    s.cycles.diffuse_bounces = 2
    s.cycles.glossy_bounces = 2
    s.cycles.transmission_bounces = 2
    s.cycles.transparent_max_bounces = 2
    s.cycles.pixel_filter_type = 'BOX'
    s.cycles.filter_width = 1.0
    s.render.resolution_x = 32
    s.render.resolution_y = 32
    s.render.resolution_percentage = 100
    s.view_settings.view_transform = 'Raw'
    s.view_settings.exposure = 0.0
    s.render.image_settings.file_format = 'HDR'
    w = bpy.data.worlds.new("W")
    s.world = w
    w.use_nodes = True
    bg = w.node_tree.nodes.get("Background")
    bg.inputs[0].default_value = (0.0, 0.0, 0.0, 1.0)
    bg.inputs[1].default_value = 0.0
    cd = bpy.data.cameras.new("C")
    cd.sensor_fit = 'VERTICAL'
    cd.angle = math.radians(20.0)
    co = bpy.data.objects.new("C", cd)
    co.location = (0.0, -3.0, 0.0)
    co.rotation_euler = (math.pi / 2.0, 0.0, 0.0)
    s.collection.objects.link(co)
    s.camera = co
    m = bpy.data.meshes.new("HairPatch")
    m.from_pydata([(-4.0, 0.0, -2.0), (4.0, 0.0, -2.0), (0.0, 0.0, 4.0)], [], [(0, 1, 2)])
    m.update()
    o = bpy.data.objects.new("HairPatch", m)
    s.collection.objects.link(o)
    mat = bpy.data.materials.new("Mat")
    mat.use_nodes = True
    nt = mat.node_tree
    nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    hair = nt.nodes.new("ShaderNodeBsdfHairPrincipled")
    hair.model = 'HUANG'
    hair.inputs[5].default_value = 1.0
    nt.links.new(hair.outputs[0], out.inputs[0])
    o.data.materials.append(mat)
    return s, bg, hair

def render_mean(s):
    tmp = out_path + ".hdr"
    s.render.filepath = tmp
    bpy.ops.render.render(write_still=True)
    img = bpy.data.images.load(tmp, check_existing=False)
    px = list(img.pixels)
    w, h = img.size[0], img.size[1]
    bpy.data.images.remove(img)
    os.remove(tmp)
    acc = [0.0, 0.0, 0.0]
    cnt = 0
    for y in range(h // 4, 3 * h // 4):
        for x in range(w // 4, 3 * w // 4):
            i = (y * w + x) * 4
            for k in range(3): acc[k] += px[i + k]
            cnt += 1
    return [acc[0] / cnt, acc[1] / cnt, acc[2] / cnt]

res = {}
# 1. COLOR + Sun (R/TT/TRT=1.0)
# Check all 3 cases with higher sample count and print exact R/TT/TRT breakdown if needed
s, bg, hair = setup_scene()
hair.parametrization = 'COLOR'
hair.inputs[0].default_value = (0.75, 0.32, 0.14, 1.0)
hair.inputs[6].default_value = 0.35
hair.inputs[9].default_value = 1.55
hair.inputs[10].default_value = 0.0
ld = bpy.data.lights.new("Sun", 'SUN')
ld.energy = 3.0
ld.angle = 0.0
lo = bpy.data.objects.new("Sun", ld)
# Align -Z of sun with -(0.3, -0.8, 0.5)
import mathutils
sun_dir = mathutils.Vector((0.25, -0.95, 0.0)).normalized()
lo.rotation_euler = (-sun_dir).to_track_quat('-Z', 'Y').to_euler()
s.collection.objects.link(lo)
res["huang_color_sun"] = render_mean(s)

# 2. MELANIN + HDRI
s, bg, hair = setup_scene()
hair.parametrization = 'MELANIN'
hair.inputs[1].default_value = 0.55
hair.inputs[2].default_value = 0.7
hair.inputs[3].default_value = (1.0, 0.9, 0.85, 1.0)
hair.inputs[6].default_value = 0.3
hair.inputs[9].default_value = 1.55
hair.inputs[10].default_value = math.radians(2.0)
bg.inputs[0].default_value = (1.2, 1.15, 1.1, 1.0)
bg.inputs[1].default_value = 1.0
res["huang_melanin_hdri"] = render_mean(s)

# 3. ABSORPTION + backlit Point
s, bg, hair = setup_scene()
hair.parametrization = 'ABSORPTION'
hair.inputs[4].default_value = (0.18, 0.55, 1.35)
hair.inputs[6].default_value = 0.25
hair.inputs[9].default_value = 1.55
hair.inputs[10].default_value = math.radians(2.0)
ld = bpy.data.lights.new("Pt", 'POINT')
ld.energy = 40.0
ld.color = (1.0, 0.95, 0.85)
ld.shadow_soft_size = 0.0
lo = bpy.data.objects.new("Pt", ld)
lo.location = (0.3, 2.0, 0.0)
s.collection.objects.link(lo)
res["huang_absorption_backlit_point"] = render_mean(s)

with open(out_path, "w", encoding="utf-8") as f:
    json.dump({"blender_version": bpy.app.version_string, "means": res}, f, indent=2)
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
             "--example", "wave203_cycles_huang_hair", "--", ae_json],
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

    tols = {
        "huang_color_sun": 0.03,
        "huang_melanin_hdri": 0.04,
        "huang_absorption_backlit_point": 0.03,
    }
    checks = []
    for k, tol in tols.items():
        a = ae_d[k]
        b = bl_d["means"][k]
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
        "wave": 203,
        "blender_version": bl_d["blender_version"],
        "passed": passed,
        "total": len(checks),
        "failed": len(checks) - passed,
        "checks": checks,
    }
    with open(OUT_JSON, "w", encoding="utf-8") as f:
        json.dump(report, f, indent=2)
    print(f"Wave 203: {passed}/{len(checks)} PASS")
    for c in checks:
        print(f"  [{'PASS' if c['pass'] else 'FAIL'}] {c['name']}: max_err={c['max_error']} (tol={c['tolerance']}) ae={c['aether']} bl={c['blender']}")
    if passed != len(checks):
        raise SystemExit(1)


if __name__ == "__main__":
    main()
