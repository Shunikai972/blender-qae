"""Wave 173 differential verification against Blender 5.2.2 LTS Cycles (float32 EXR, BOX filter):
1) POINT light inverse-square law (100W at (1,2,3), radius=0)
2) SPOT light cone + smoothstep blend (200W, spot_size=1.1 rad, spot_blend=0.6, off-axis)
3) AREA rect light normalized (150W, 2.0m x 1.5m overhead pointing -Z)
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
    with tempfile.TemporaryDirectory(prefix="_w173_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json, mathutils

def render_case(out_path, kind):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 512
    sc.cycles.max_bounces = 2
    sc.cycles.use_denoising = False
    sc.cycles.pixel_filter_type = 'BOX'
    sc.cycles.filter_width = 1.0
    sc.render.resolution_x = 16
    sc.render.resolution_y = 16
    sc.render.image_settings.file_format = 'OPEN_EXR'
    sc.render.image_settings.color_depth = '32'
    sc.view_settings.view_transform = 'Raw'
    w = bpy.data.worlds.new("W"); w.use_nodes = True; sc.world = w
    w.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.0
    cam_pos = mathutils.Vector((0.0, -4.0, 4.0))
    cam_tgt = mathutils.Vector((0.0, 2.0, 0.0))
    bpy.ops.object.camera_add(location=cam_pos)
    cam = bpy.context.active_object
    cam.rotation_euler = (cam_tgt - cam_pos).to_track_quat('-Z', 'Y').to_euler()
    cam.data.angle_y = 0.6911112
    cam.data.sensor_fit = 'VERTICAL'
    sc.camera = cam

    bpy.ops.mesh.primitive_plane_add(size=20.0, location=(0.0, 2.0, 0.0))
    fl = bpy.context.active_object
    mf = bpy.data.materials.new("MF"); mf.use_nodes = True; ntf = mf.node_tree; ntf.nodes.clear()
    of = ntf.nodes.new("ShaderNodeOutputMaterial")
    p = ntf.nodes.new("ShaderNodeBsdfPrincipled")
    p.inputs["Base Color"].default_value = (0.8, 0.6, 0.4, 1.0)
    p.inputs["Roughness"].default_value = 1.0
    p.inputs["Specular IOR Level"].default_value = 0.0
    ntf.links.new(p.outputs["BSDF"], of.inputs["Surface"])
    fl.data.materials.append(mf)

    if kind == "point_light_inverse_sq":
        ld = bpy.data.lights.new("L", type='POINT')
        ld.energy = 100.0; ld.color = (1.0, 0.9, 0.8); ld.shadow_soft_size = 0.0
        lo = bpy.data.objects.new("L", ld); lo.location = (1.0, 2.0, 3.0)
    elif kind == "spot_light_cone_blend":
        ld = bpy.data.lights.new("L", type='SPOT')
        ld.energy = 200.0; ld.color = (0.8, 0.9, 1.0); ld.shadow_soft_size = 0.0
        ld.spot_size = 1.1; ld.spot_blend = 0.6
        lo = bpy.data.objects.new("L", ld); lo.location = (1.5, 2.0, 3.0)
        lo.rotation_euler = mathutils.Vector((-0.35, 0.0, -1.0)).to_track_quat('-Z', 'Y').to_euler()
    else:
        ld = bpy.data.lights.new("L", type='AREA')
        ld.shape = 'RECTANGLE'; ld.size = 2.0; ld.size_y = 1.5
        ld.energy = 150.0; ld.color = (1.0, 0.85, 0.7)
        lo = bpy.data.objects.new("L", ld); lo.location = (0.0, 2.0, 3.0)
    bpy.context.collection.objects.link(lo)

    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    px = bpy.data.images.load(out_path).pixels[:]
    # Blender bottom-up row 7 matches AETHER top-down row 8
    idx = (7 * 16 + 8) * 4
    return [float(px[idx]), float(px[idx + 1]), float(px[idx + 2])]

keys = ("point_light_inverse_sq", "spot_light_cone_blend", "area_rect_normalized")
res = {{k: render_case(rf"{td}\{{k}}.exr", k) for k in keys}}
print("BL_W173:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W173:")][0]
        bl_data = json.loads(bl_line.split("BL_W173:", 1)[1])

        ae_data = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave173_cycles_lights", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())

        checks = []
        for k, tol in [
            ("point_light_inverse_sq", 0.005),
            ("spot_light_cone_blend", 0.005),
            ("area_rect_normalized", 0.03),
        ]:
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            checks.append({"name": f"cycles_vulkan_{k}", "passed": err < tol, "max_err": err, "tol": tol, "blender": bl_data[k], "aether": ae_data[k]})
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {"wave": 173, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": failed, "checks": checks}
        out_p = os.path.join(ROOT, "mapping", "wave173_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
