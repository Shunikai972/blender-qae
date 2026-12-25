"""Wave 186 differential verification against Blender 5.2.2 LTS Cycles (float32 EXR, BOX filter):
1) Tinted Principled BSDF glass slab over emissive backdrop + uniform HDRI
2) Rough Principled BSDF glass (roughness=0.25, Heitz GGX VNDF) under uniform HDRI
3) Smooth ShaderNodeBsdfGlass slab over emissive backdrop + uniform HDRI
4) Principled BSDF Sheen + Clearcoat multi-lobe dielectric under sun + uniform HDRI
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
    with tempfile.TemporaryDirectory(prefix="_w186_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json, math, mathutils

def make_uniform_env(sc, rgb):
    w = bpy.data.worlds.new("W"); w.use_nodes = True; sc.world = w
    nt = w.node_tree; nt.nodes.clear()
    wo = nt.nodes.new("ShaderNodeOutputWorld")
    bg = nt.nodes.new("ShaderNodeBackground"); bg.inputs["Strength"].default_value = 1.0
    et = nt.nodes.new("ShaderNodeTexEnvironment")
    img = bpy.data.images.new("Env", width=8, height=4, alpha=True, float_buffer=True)
    img.pixels[:] = [rgb[0], rgb[1], rgb[2], 1.0] * (8 * 4)
    et.image = img
    nt.links.new(et.outputs["Color"], bg.inputs["Color"])
    nt.links.new(bg.outputs["Background"], wo.inputs["Surface"])

def render_case(out_path, kind):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 2048 if 'rough' in kind else 1024
    sc.cycles.use_adaptive_sampling = False
    sc.cycles.max_bounces = 8
    sc.cycles.transmission_bounces = 8
    sc.cycles.glossy_bounces = 8
    sc.cycles.diffuse_bounces = 8
    sc.cycles.use_denoising = False
    sc.cycles.pixel_filter_type = 'BOX'
    sc.cycles.filter_width = 1.0
    sc.render.resolution_x = 16
    sc.render.resolution_y = 16
    sc.render.image_settings.file_format = 'OPEN_EXR'
    sc.render.image_settings.color_depth = '32'
    sc.view_settings.view_transform = 'Raw'
    make_uniform_env(sc, (0.6, 0.75, 1.0))

    bpy.ops.object.camera_add(location=(0, -4, 0), rotation=(1.5707963, 0, 0))
    sc.camera = bpy.context.active_object

    if kind == 'principled_sheen_coat_hdri':
        ld = bpy.data.lights.new("Sun", type='SUN'); ld.energy = 2.5; ld.angle = 0.0
        lo = bpy.data.objects.new("Sun", ld); bpy.context.collection.objects.link(lo)
        lo.rotation_euler = mathutils.Vector((0.0, -0.5, 0.8660254)).normalized().to_track_quat('Z', 'Y').to_euler()

    bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0, 0.5, 0))
    sl = bpy.context.active_object
    sl.scale = (8.0, 1.0, 8.0)
    ms = bpy.data.materials.new("S"); ms.use_nodes = True; ns = ms.node_tree; ns.nodes.clear()
    os_n = ns.nodes.new("ShaderNodeOutputMaterial")
    if kind == 'bsdf_glass_smooth':
        g = ns.nodes.new("ShaderNodeBsdfGlass")
        g.distribution = 'GGX'
        g.inputs["Color"].default_value = (0.8, 0.95, 1.0, 1.0)
        g.inputs["Roughness"].default_value = 0.0
        g.inputs["IOR"].default_value = 1.5
        ns.links.new(g.outputs["BSDF"], os_n.inputs["Surface"])
    else:
        p = ns.nodes.new("ShaderNodeBsdfPrincipled")
        if kind == 'principled_glass_slab_tinted':
            p.inputs["Base Color"].default_value = (0.6, 0.9, 0.7, 1.0)
            p.inputs["Roughness"].default_value = 0.0
            p.inputs["Transmission Weight"].default_value = 1.0
            p.inputs["IOR"].default_value = 1.5
        elif kind == 'principled_rough_glass_hdri':
            p.inputs["Base Color"].default_value = (0.9, 0.85, 0.95, 1.0)
            p.inputs["Roughness"].default_value = 0.25
            p.inputs["Transmission Weight"].default_value = 1.0
            p.inputs["IOR"].default_value = 1.5
        elif kind == 'principled_sheen_coat_hdri':
            p.inputs["Base Color"].default_value = (0.3, 0.4, 0.8, 1.0)
            p.inputs["Roughness"].default_value = 0.4
            p.inputs["Sheen Weight"].default_value = 0.8
            p.inputs["Coat Weight"].default_value = 0.6
            p.inputs["Coat Roughness"].default_value = 0.1
        ns.links.new(p.outputs["BSDF"], os_n.inputs["Surface"])
    sl.data.materials.append(ms)

    if kind in ('principled_glass_slab_tinted', 'bsdf_glass_smooth'):
        bpy.ops.mesh.primitive_plane_add(size=40.0, location=(0, 3, 0), rotation=(1.5707963, 0, 0))
        bo = bpy.context.active_object
        mb = bpy.data.materials.new("B"); mb.use_nodes = True; nb = mb.node_tree; nb.nodes.clear()
        ob = nb.nodes.new("ShaderNodeOutputMaterial")
        em = nb.nodes.new("ShaderNodeEmission"); em.inputs["Color"].default_value = (2.0, 1.8, 1.6, 1.0)
        nb.links.new(em.outputs["Emission"], ob.inputs["Surface"])
        bo.data.materials.append(mb)

    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    px = bpy.data.images.load(out_path).pixels[:]
    idx = (7 * 16 + 8) * 4
    return [float(px[idx]), float(px[idx + 1]), float(px[idx + 2])]

keys = ("principled_glass_slab_tinted", "principled_rough_glass_hdri", "bsdf_glass_smooth", "principled_sheen_coat_hdri")
res = {{k: render_case(rf"{td}\{{k}}.exr", k) for k in keys}}
print("BL_W186:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W186:")][0]
        bl_data = json.loads(bl_line.split("BL_W186:", 1)[1])

        ae_data = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave186_cycles_glass_hdr", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())

        checks = []
        for k, tol in [
            ("principled_glass_slab_tinted", 0.025),
            ("principled_rough_glass_hdri", 0.03),
            ("bsdf_glass_smooth", 0.025),
            ("principled_sheen_coat_hdri", 0.03),
        ]:
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            checks.append({"name": f"cycles_vulkan_{k}", "passed": err < tol, "max_err": err, "tol": tol, "blender": bl_data[k], "aether": ae_data[k]})
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {"wave": 186, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": failed, "checks": checks}
        out_p = os.path.join(ROOT, "mapping", "wave186_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
