"""Wave 171 differential verification against Blender 5.2.2 LTS Cycles (float32 EXR, BOX filter):
1) Principled BSDF dielectric Thin Film Iridescence (450 nm, IOR 1.33 over IOR 1.5 black dielectric)
2) Principled BSDF conductor Thin Film Iridescence (300 nm, IOR 1.5 over [0.8, 0.6, 0.2] metal)
3) Principled BSDF chromatic Subsurface Radius [1.0, 0.2, 0.1] * Scale 0.2 (3D RANDOM_WALK SSS)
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
    with tempfile.TemporaryDirectory(prefix="_w171_", dir=tmp_dir) as td:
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

    if kind == "sss_rgb_radius":
        bpy.ops.mesh.primitive_cube_add(size=4.0, location=(0, 4, 0))
    else:
        bpy.ops.mesh.primitive_plane_add(size=20.0, location=(0, 2, 0), rotation=(1.5707963, 0, 0))
    o = bpy.context.active_object
    m = bpy.data.materials.new("M"); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    p = nt.nodes.new("ShaderNodeBsdfPrincipled")
    if kind == "thinfilm_dielectric_450nm":
        p.inputs["Base Color"].default_value = (0.0, 0.0, 0.0, 1.0)
        p.inputs["Roughness"].default_value = 0.25
        p.inputs["Metallic"].default_value = 0.0
        p.inputs["IOR"].default_value = 1.5
        p.inputs["Thin Film Thickness"].default_value = 450.0
        p.inputs["Thin Film IOR"].default_value = 1.33
    elif kind == "thinfilm_metal_300nm":
        p.inputs["Base Color"].default_value = (0.8, 0.6, 0.2, 1.0)
        p.inputs["Roughness"].default_value = 0.25
        p.inputs["Metallic"].default_value = 1.0
        p.inputs["Thin Film Thickness"].default_value = 300.0
        p.inputs["Thin Film IOR"].default_value = 1.5
    else:
        p.inputs["Base Color"].default_value = (0.8, 0.6, 0.5, 1.0)
        p.inputs["Roughness"].default_value = 1.0
        p.inputs["Specular IOR Level"].default_value = 0.0
        p.inputs["Subsurface Weight"].default_value = 1.0
        p.inputs["Subsurface Scale"].default_value = 0.2
        p.inputs["Subsurface Radius"].default_value = (1.0, 0.2, 0.1)
        p.inputs["IOR"].default_value = 1.4
    nt.links.new(p.outputs["BSDF"], out.inputs["Surface"])
    o.data.materials.append(m)
    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    px = bpy.data.images.load(out_path).pixels[:]
    idx = (8 * 16 + 8) * 4
    return [float(px[idx]), float(px[idx + 1]), float(px[idx + 2])]

keys = ("thinfilm_dielectric_450nm", "thinfilm_metal_300nm", "sss_rgb_radius")
res = {{k: render_case(rf"{td}\{{k}}.exr", k) for k in keys}}
print("BL_W171:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W171:")][0]
        bl_data = json.loads(bl_line.split("BL_W171:", 1)[1])

        ae_data = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave171_cycles_thinfilm_sss", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())

        checks = []
        for k, tol, is_rel in [
            ("thinfilm_dielectric_450nm", 0.06, False),
            ("thinfilm_metal_300nm", 0.02, True),
            ("sss_rgb_radius", 0.08, False),
        ]:
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            rel_err = max(abs(ae_data[k][i] - bl_data[k][i]) / max(abs(bl_data[k][i]), 1e-6) for i in range(3))
            metric = rel_err if is_rel else err
            checks.append({
                "name": f"cycles_vulkan_{k}",
                "passed": metric < tol,
                "max_err": err,
                "max_rel_err": rel_err,
                "tol": tol,
                "tol_kind": "relative" if is_rel else "absolute",
                "blender": bl_data[k],
                "aether": ae_data[k],
            })
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {"wave": 171, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": failed, "checks": checks}
        out_p = os.path.join(ROOT, "mapping", "wave171_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
