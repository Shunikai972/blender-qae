"""Wave 198 differential verification — Exact Cycles Chiang 2016 Principled Hair BSDF vs Blender 5.2.2 LTS:
0) COLOR parametrization under direct Sun
1) MELANIN parametrization + Coat=0.5 under uniform HDRI (importance sampling!)
2) ABSORPTION parametrization backlit by Point light (TT transmission!)
"""
import json
import os
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"


def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w198_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json, math, mathutils, os

def run_case(name, param, color, melanin, redness, rough, rad_rough, coat, ior, offset, env_rgb, sun_dir, sun_e, pt):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'; sc.cycles.device = 'CPU'
    sc.cycles.samples = 2048; sc.cycles.use_adaptive_sampling = False
    sc.cycles.max_bounces = 4; sc.cycles.glossy_bounces = 4; sc.cycles.transmission_bounces = 4
    sc.cycles.use_denoising = False; sc.cycles.pixel_filter_type = 'BOX'; sc.cycles.filter_width = 1.0
    sc.render.resolution_x = 32; sc.render.resolution_y = 32
    sc.render.image_settings.file_format = 'OPEN_EXR'; sc.render.image_settings.color_depth = '32'
    sc.view_settings.view_transform = 'Raw'

    w = bpy.data.worlds.new("W"); w.use_nodes = True; sc.world = w
    bg = w.node_tree.nodes["Background"]
    bg.inputs["Color"].default_value = (*env_rgb, 1.0)
    bg.inputs["Strength"].default_value = 1.0 if any(v > 0 for v in env_rgb) else 0.0

    bpy.ops.object.camera_add(location=(0, -4, 0), rotation=(1.5707963, 0, 0))
    cam = bpy.context.active_object
    cam.data.sensor_fit = 'VERTICAL'; cam.data.angle_y = math.radians(28.0)
    sc.camera = cam

    if sun_e > 0:
        ld = bpy.data.lights.new("Sun", type='SUN'); ld.energy = sun_e; ld.angle = 0.0
        lo = bpy.data.objects.new("Sun", ld); bpy.context.collection.objects.link(lo)
        lo.rotation_euler = mathutils.Vector(sun_dir).to_track_quat('Z', 'Y').to_euler()
    if pt is not None:
        pos, col, en = pt
        ld = bpy.data.lights.new("Pt", type='POINT'); ld.energy = en; ld.color = col; ld.shadow_soft_size = 0.0
        lo = bpy.data.objects.new("Pt", ld); lo.location = pos; bpy.context.collection.objects.link(lo)

    me = bpy.data.meshes.new("Tri")
    me.from_pydata([(-4.0, 0.0, -2.0), (4.0, 0.0, -2.0), (0.0, 0.0, 4.0)], [], [(0, 1, 2)])
    me.update()
    uv = me.uv_layers.new(name="UVMap")
    uv.data[0].uv = (0.0, 0.0); uv.data[1].uv = (1.0, 0.0); uv.data[2].uv = (0.5, 1.0)
    obj = bpy.data.objects.new("Tri", me)
    bpy.context.collection.objects.link(obj)
    mat = bpy.data.materials.new("H"); mat.use_nodes = True; nt = mat.node_tree; nt.nodes.clear()
    om = nt.nodes.new("ShaderNodeOutputMaterial")
    h = nt.nodes.new("ShaderNodeBsdfHairPrincipled")
    h.model = 'CHIANG'
    h.parametrization = param
    h.inputs[0].default_value = (*color, 1.0)
    h.inputs[1].default_value = melanin
    h.inputs[2].default_value = redness
    h.inputs[3].default_value = (1.0, 1.0, 1.0, 1.0)
    h.inputs[4].default_value = color
    h.inputs[6].default_value = rough
    h.inputs[7].default_value = rad_rough
    h.inputs[8].default_value = coat
    h.inputs[9].default_value = ior
    h.inputs[10].default_value = offset
    h.inputs[11].default_value = 0.0
    h.inputs[12].default_value = 0.0
    nt.links.new(h.outputs["BSDF"], om.inputs["Surface"])
    obj.data.materials.append(mat)

    out = os.path.join(r"{td}", f"{{name}}.exr")
    sc.render.filepath = out
    bpy.ops.render.render(write_still=True)
    px = bpy.data.images.load(out).pixels[:]
    a = [0.0, 0.0, 0.0]
    for dy in range(4):
        for dx in range(4):
            i = ((14 + dy) * 32 + (14 + dx)) * 4
            for c in range(3): a[c] += float(px[i + c])
    return [v / 16.0 for v in a]

res = {{
    "chiang_color_sun": run_case("c0", 'COLOR', (0.7, 0.35, 0.15), 0.0, 0.0, 0.3, 0.3, 0.0, 1.55, 0.034906585, (0.0, 0.0, 0.0), (0, -1, 0), 3.0, None),
    "chiang_melanin_hdri_coat": run_case("c1", 'MELANIN', (1.0, 1.0, 1.0), 0.65, 0.85, 0.35, 0.4, 0.5, 1.55, 0.034906585, (0.35, 0.42, 0.52), (0, -1, 0), 0.0, None),
    "chiang_absorption_backlit_point": run_case("c2", 'ABSORPTION', (0.25, 0.65, 1.4), 0.0, 0.0, 0.25, 0.3, 0.0, 1.55, 0.034906585, (0.0, 0.0, 0.0), (0, 1, 0), 0.0, ((0.3, 2.0, 0.0), (1.0, 0.9, 0.8), 60.0)),
}}
print("BL_W198:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python-exit-code", "1", "--python", ps],
                            capture_output=True, text=True)
        if bl.returncode != 0:
            print("BL_STDOUT:", bl.stdout[-2000:], file=sys.stderr)
            print("BL_STDERR:", bl.stderr[-2000:], file=sys.stderr)
            sys.exit(bl.returncode)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W198:")][0]
        bl_data = json.loads(bl_line.split("BL_W198:", 1)[1])

        ae = subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave198_cycles_chiang_hair", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        )
        ae_data = json.loads(ae.stdout.strip())

        checks = []
        for k, tol in [
            ("chiang_color_sun", 0.04),
            ("chiang_melanin_hdri_coat", 0.04),
            ("chiang_absorption_backlit_point", 0.04),
        ]:
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            checks.append({"name": f"cycles_vulkan_{k}", "passed": err < tol, "max_err": err, "tol": tol, "blender": bl_data[k], "aether": ae_data[k]})
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {"wave": 198, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": failed, "checks": checks}
        out_p = os.path.join(ROOT, "mapping", "wave198_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
