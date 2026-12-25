"""Wave 167 differential verification against Blender 5.2.2 LTS Cycles (float32 EXR, BOX filter):
1) Principled BSDF Sheen grazing angle (Zeltner 2022 LTC, rx=20 deg, Sheen Weight=1, Roughness=0.3, Tint=[0.9,0.4,0.2])
2) Principled BSDF Sheen closure_layering_weight attenuation (rx=20 deg, bright diffuse [0.8,0.8,0.8], Tint=[0.2,0.6,1.0])
3) Principled BSDF Diffuse Roughness=1.0 (Fujii Oren-Nayar + OpenPBR multi-scatter, rx=20 deg)
4) Standalone ShaderNodeBsdfDiffuse Roughness=0.8 (Fujii Oren-Nayar + OpenPBR multi-scatter, rx=20 deg)
"""
import json
import math
import os
import subprocess
import sys
import tempfile

ROOT = os.path.abspath(os.path.join(os.path.dirname(__file__), "..", ".."))
BLENDER = r"C:\Program Files\Blender Foundation\Blender 5.2\blender.exe"


def main():
    tmp_dir = os.path.join(ROOT, "tests")
    os.makedirs(tmp_dir, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="_w167_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json, math, mathutils

def render_case(out_path, kind):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 128
    sc.cycles.max_bounces = 4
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
    bpy.ops.object.camera_add(location=(0, -6, 0), rotation=(1.5707963, 0, 0))
    sc.camera = bpy.context.active_object
    ld = bpy.data.lights.new("Sun", type='SUN'); ld.energy = 3.1415927; ld.angle = 0.0
    lo = bpy.data.objects.new("Sun", ld); bpy.context.collection.objects.link(lo)
    lo.rotation_euler = mathutils.Vector((0, -1, 0)).to_track_quat('Z', 'Y').to_euler()

    bpy.ops.mesh.primitive_plane_add(size=24.0, location=(0, 2, 0), rotation=(math.radians(20.0), 0, 0))
    o = bpy.context.active_object
    m = bpy.data.materials.new("M"); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    if kind == "bsdf_diffuse_oren_nayar":
        d = nt.nodes.new("ShaderNodeBsdfDiffuse")
        d.inputs["Color"].default_value = (0.8, 0.4, 0.2, 1.0)
        d.inputs["Roughness"].default_value = 0.8
        nt.links.new(d.outputs["BSDF"], out.inputs["Surface"])
    else:
        p = nt.nodes.new("ShaderNodeBsdfPrincipled")
        p.inputs["Roughness"].default_value = 1.0
        p.inputs["Specular IOR Level"].default_value = 0.0
        if kind == "principled_sheen_grazing":
            p.inputs["Base Color"].default_value = (0.1, 0.1, 0.1, 1.0)
            p.inputs["Sheen Weight"].default_value = 1.0
            p.inputs["Sheen Roughness"].default_value = 0.3
            p.inputs["Sheen Tint"].default_value = (0.9, 0.4, 0.2, 1.0)
        elif kind == "principled_sheen_layering":
            p.inputs["Base Color"].default_value = (0.8, 0.8, 0.8, 1.0)
            p.inputs["Sheen Weight"].default_value = 1.0
            p.inputs["Sheen Roughness"].default_value = 0.5
            p.inputs["Sheen Tint"].default_value = (0.2, 0.6, 1.0, 1.0)
        elif kind == "principled_oren_nayar_grazing":
            p.inputs["Base Color"].default_value = (0.7, 0.5, 0.3, 1.0)
            p.inputs["Diffuse Roughness"].default_value = 1.0
        nt.links.new(p.outputs["BSDF"], out.inputs["Surface"])
    o.data.materials.append(m)
    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    px = bpy.data.images.load(out_path).pixels[:]
    idx = (8 * 16 + 8) * 4
    return [float(px[idx]), float(px[idx + 1]), float(px[idx + 2])]

keys = ("principled_sheen_grazing", "principled_sheen_layering", "principled_oren_nayar_grazing", "bsdf_diffuse_oren_nayar")
res = {{k: render_case(rf"{td}\{{k}}.exr", k) for k in keys}}
print("BL_W167:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W167:")][0]
        bl_data = json.loads(bl_line.split("BL_W167:", 1)[1])

        ae_data = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave167_cycles_sheen", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())

        checks = []
        for k, tol in [
            ("principled_sheen_grazing", 0.002),
            ("principled_sheen_layering", 0.002),
            ("principled_oren_nayar_grazing", 0.001),
            ("bsdf_diffuse_oren_nayar", 0.001),
        ]:
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            checks.append({"name": f"cycles_vulkan_{k}", "passed": err < tol, "max_err": err, "tol": tol, "blender": bl_data[k], "aether": ae_data[k]})
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {"wave": 167, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": failed, "checks": checks}
        out_p = os.path.join(ROOT, "mapping", "wave167_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
