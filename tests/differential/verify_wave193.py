"""Wave 193 differential verification against Blender 5.2.2 LTS Cycles (float32 EXR, BOX filter):
1) Point light (40 W) on Metallic Thin Film conductor (450 nm, IOR 1.45)
2) Backlit Spot light (100 W) through Principled Thin Wall SSS (aniso=0.6)
3) Normalized AreaRect light (100 W, 2x2) on Diffuse Toon BSDF (size=0.7)
4) Point light (50 W) on Anisotropic GGX+MS BSDF (aniso=0.6, roughness=0.25)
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
    with tempfile.TemporaryDirectory(prefix="_w193_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json, math, mathutils

def render_case(out_path, kind):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 1024 if 'sss' in kind else 512
    sc.cycles.use_adaptive_sampling = False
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
    bpy.ops.object.camera_add(location=(0, -4, 0), rotation=(1.5707963, 0, 0))
    sc.camera = bpy.context.active_object

    if kind == 'point_thin_film_conductor':
        ld = bpy.data.lights.new("L", type='POINT'); ld.energy = 40.0; ld.shadow_soft_size = 0.0
        lo = bpy.data.objects.new("L", ld); lo.location = (0, -2.5, 0)
    elif kind == 'spot_thin_wall_sss_backlit':
        ld = bpy.data.lights.new("L", type='SPOT'); ld.energy = 100.0; ld.shadow_soft_size = 0.0
        ld.spot_size = 1.5; ld.spot_blend = 0.2
        lo = bpy.data.objects.new("L", ld); lo.location = (0, 2.5, 0)
        lo.rotation_euler = mathutils.Vector((0, 1, 0)).to_track_quat('Z', 'Y').to_euler()
    elif kind == 'area_toon_bsdf':
        ld = bpy.data.lights.new("L", type='AREA'); ld.shape = 'RECTANGLE'; ld.size = 2.0; ld.size_y = 2.0
        ld.energy = 100.0; ld.normalize = True
        lo = bpy.data.objects.new("L", ld); lo.location = (0, -2.5, 0)
        lo.rotation_euler = mathutils.Vector((0, -1, 0)).to_track_quat('Z', 'Y').to_euler()
    else:
        ld = bpy.data.lights.new("L", type='POINT'); ld.energy = 50.0; ld.shadow_soft_size = 0.0
        lo = bpy.data.objects.new("L", ld); lo.location = (0.5, -2.5, 0.5)
    bpy.context.collection.objects.link(lo)

    bpy.ops.mesh.primitive_plane_add(size=8.0, location=(0, 0, 0), rotation=(1.5707963, 0, 0))
    po = bpy.context.active_object
    mp = bpy.data.materials.new("M"); mp.use_nodes = True; nt = mp.node_tree; nt.nodes.clear()
    om = nt.nodes.new("ShaderNodeOutputMaterial")
    if kind == 'point_thin_film_conductor':
        p = nt.nodes.new("ShaderNodeBsdfPrincipled")
        p.inputs["Base Color"].default_value = (0.9, 0.75, 0.55, 1.0)
        p.inputs["Metallic"].default_value = 1.0
        p.inputs["Roughness"].default_value = 0.3
        p.inputs["Thin Film Thickness"].default_value = 450.0
        p.inputs["Thin Film IOR"].default_value = 1.45
        nt.links.new(p.outputs["BSDF"], om.inputs["Surface"])
    elif kind == 'spot_thin_wall_sss_backlit':
        p = nt.nodes.new("ShaderNodeBsdfPrincipled")
        p.inputs["Base Color"].default_value = (0.9, 0.5, 0.3, 1.0)
        p.inputs["Roughness"].default_value = 0.5
        p.inputs["Subsurface Weight"].default_value = 1.0
        p.inputs["Subsurface Anisotropy"].default_value = 0.6
        p.inputs["Specular IOR Level"].default_value = 0.0
        if "Thin Wall" in p.inputs:
            p.inputs["Thin Wall"].default_value = True
        nt.links.new(p.outputs["BSDF"], om.inputs["Surface"])
    elif kind == 'area_toon_bsdf':
        t = nt.nodes.new("ShaderNodeBsdfToon")
        t.inputs["Color"].default_value = (0.8, 0.3, 0.2, 1.0)
        t.inputs["Size"].default_value = 0.7
        t.inputs["Smooth"].default_value = 0.0
        nt.links.new(t.outputs["BSDF"], om.inputs["Surface"])
    else:
        a = nt.nodes.new("ShaderNodeBsdfAnisotropic")
        a.distribution = 'MULTI_GGX'
        a.inputs["Color"].default_value = (0.9, 0.7, 0.4, 1.0)
        a.inputs["Roughness"].default_value = 0.25
        a.inputs["Anisotropy"].default_value = 0.6
        tg = nt.nodes.new("ShaderNodeTangent")
        tg.direction_type = 'UV_MAP'
        nt.links.new(tg.outputs["Tangent"], a.inputs["Tangent"])
        nt.links.new(a.outputs["BSDF"], om.inputs["Surface"])
    po.data.materials.append(mp)

    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    px = bpy.data.images.load(out_path).pixels[:]
    idx = (7 * 16 + 8) * 4
    return [float(px[idx]), float(px[idx + 1]), float(px[idx + 2])]

keys = ("point_thin_film_conductor", "spot_thin_wall_sss_backlit", "area_toon_bsdf", "point_aniso_bsdf")
res = {{k: render_case(rf"{td}\{{k}}.exr", k) for k in keys}}
print("BL_W193:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W193:")][0]
        bl_data = json.loads(bl_line.split("BL_W193:", 1)[1])

        ae_data = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave193_cycles_analytic_closures", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())

        checks = []
        for k, tol in [
            ("point_thin_film_conductor", 0.06),  # ~2% rel on 2.92 HDR peak (W171 multi-scatter Fss approximation)
            ("spot_thin_wall_sss_backlit", 0.02),
            ("area_toon_bsdf", 0.02),
            ("point_aniso_bsdf", 0.02),
        ]:
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            checks.append({"name": f"cycles_vulkan_{k}", "passed": err < tol, "max_err": err, "tol": tol, "blender": bl_data[k], "aether": ae_data[k]})
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {"wave": 193, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": failed, "checks": checks}
        out_p = os.path.join(ROOT, "mapping", "wave193_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
