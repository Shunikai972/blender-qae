"""Wave 168 differential verification against Blender 5.2.2 LTS Cycles (float32 EXR, BOX filter):
1) Principled BSDF Alpha=0.4 over green emission card (with red Emission Color on foreground)
2) Principled BSDF Emission Color=[0.4,0.8,1.0]*2.0 attenuated by Coat Weight=1.0 & Coat Tint=[0.8,0.25,0.5]
3) Principled BSDF Metallic=1.0 GGX + F82 Specular Tint=[0.3,0.5,0.9] on 15 deg grazing tilted plane
4) Principled BSDF dielectric Specular IOR Level=0.8 + Specular Tint=[1.0,0.3,0.2] GGX lobe + diffuse attenuation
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
    with tempfile.TemporaryDirectory(prefix="_w168_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json, math, mathutils

def render_case(out_path, kind):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 256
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

    if kind in ("principled_metallic_f82", "principled_dielectric_spec_tint"):
        ld = bpy.data.lights.new("Sun", type='SUN'); ld.energy = 3.1415927; ld.angle = 0.0
        lo = bpy.data.objects.new("Sun", ld); bpy.context.collection.objects.link(lo)
        lo.rotation_euler = mathutils.Vector((0, -1, 0)).to_track_quat('Z', 'Y').to_euler()

    if kind == "principled_alpha_blend":
        bpy.ops.mesh.primitive_plane_add(size=20.0, location=(0, 4, 0), rotation=(1.5707963, 0, 0))
        bg = bpy.context.active_object
        mb = bpy.data.materials.new("MB"); mb.use_nodes = True; ntb = mb.node_tree; ntb.nodes.clear()
        ob = ntb.nodes.new("ShaderNodeOutputMaterial")
        em = ntb.nodes.new("ShaderNodeEmission")
        em.inputs["Color"].default_value = (0.0, 1.0, 0.0, 1.0)
        em.inputs["Strength"].default_value = 2.0
        ntb.links.new(em.outputs["Emission"], ob.inputs["Surface"])
        bg.data.materials.append(mb)

    rot_x = math.radians(15.0) if kind == "principled_metallic_f82" else 1.5707963
    bpy.ops.mesh.primitive_plane_add(size=24.0, location=(0, 2, 0), rotation=(rot_x, 0, 0))
    o = bpy.context.active_object
    m = bpy.data.materials.new("M"); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    p = nt.nodes.new("ShaderNodeBsdfPrincipled")
    if kind == "principled_alpha_blend":
        p.inputs["Base Color"].default_value = (0.0, 0.0, 0.0, 1.0)
        p.inputs["Roughness"].default_value = 1.0
        p.inputs["Specular IOR Level"].default_value = 0.0
        p.inputs["Emission Color"].default_value = (1.0, 0.0, 0.0, 1.0)
        p.inputs["Emission Strength"].default_value = 1.0
        p.inputs["Alpha"].default_value = 0.4
    elif kind == "principled_emission_coat_tint":
        p.inputs["Base Color"].default_value = (0.0, 0.0, 0.0, 1.0)
        p.inputs["Roughness"].default_value = 1.0
        p.inputs["Specular IOR Level"].default_value = 0.0
        p.inputs["Emission Color"].default_value = (0.4, 0.8, 1.0, 1.0)
        p.inputs["Emission Strength"].default_value = 2.0
        p.inputs["Coat Weight"].default_value = 1.0
        p.inputs["Coat Tint"].default_value = (0.8, 0.25, 0.5, 1.0)
    elif kind == "principled_metallic_f82":
        p.inputs["Base Color"].default_value = (0.8, 0.6, 0.2, 1.0)
        p.inputs["Metallic"].default_value = 1.0
        p.inputs["Roughness"].default_value = 0.35
        p.inputs["Specular Tint"].default_value = (0.3, 0.5, 0.9, 1.0)
    else:
        p.inputs["Base Color"].default_value = (0.2, 0.4, 0.8, 1.0)
        p.inputs["Metallic"].default_value = 0.0
        p.inputs["Roughness"].default_value = 0.3
        p.inputs["Specular IOR Level"].default_value = 0.8
        p.inputs["Specular Tint"].default_value = (1.0, 0.3, 0.2, 1.0)
    nt.links.new(p.outputs["BSDF"], out.inputs["Surface"])
    o.data.materials.append(m)
    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    px = bpy.data.images.load(out_path).pixels[:]
    idx = (8 * 16 + 8) * 4
    return [float(px[idx]), float(px[idx + 1]), float(px[idx + 2])]

keys = ("principled_alpha_blend", "principled_emission_coat_tint", "principled_metallic_f82", "principled_dielectric_spec_tint")
res = {{k: render_case(rf"{td}\{{k}}.exr", k) for k in keys}}
print("BL_W168:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W168:")][0]
        bl_data = json.loads(bl_line.split("BL_W168:", 1)[1])

        ae_data = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave168_cycles_principled_full", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())

        checks = []
        for k, tol in [
            ("principled_alpha_blend", 0.08),
            ("principled_emission_coat_tint", 0.01),
            ("principled_metallic_f82", 0.03),
            ("principled_dielectric_spec_tint", 0.03),
        ]:
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            checks.append({"name": f"cycles_vulkan_{k}", "passed": err < tol, "max_err": err, "tol": tol, "blender": bl_data[k], "aether": ae_data[k]})
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {"wave": 168, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": failed, "checks": checks}
        out_p = os.path.join(ROOT, "mapping", "wave168_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
