"""Wave 178 differential verification against Blender 5.2.2 LTS Cycles (float32 EXR, BOX filter):
1) Equirectangular HDRI World Environment (exact projection.h mapping, strength=1.5)
2) Principled BSDF Coat Normal (tilted 15 deg around X -> distinct GGX peak)
3) Principled BSDF Tangent (Z-aligned tangent on Anisotropic=0.8 metal)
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
    with tempfile.TemporaryDirectory(prefix="_w178_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json, mathutils

def make_env_img(path):
    img = bpy.data.images.new("Env", width=4, height=2, alpha=True, float_buffer=True)
    # Row 0 (south), row 1 (north); exact match with wave178_cycles_env_32.rs
    vals = [
        [0.4, 0.2, 0.1, 1.0], [0.1, 0.8, 0.2, 1.0], [0.9, 0.1, 0.1, 1.0], [0.2, 0.2, 0.9, 1.0],
        [0.8, 0.6, 0.2, 1.0], [0.2, 1.2, 0.6, 1.0], [1.6, 0.3, 0.2, 1.0], [0.3, 0.5, 1.4, 1.0],
    ]
    img.pixels[:] = [c for px in vals for c in px]
    img.filepath_raw = path
    img.file_format = 'OPEN_EXR'
    img.save()
    return img

def render_case(out_path, kind, env_path):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 256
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
    if kind == "hdri_bg":
        w.node_tree.nodes.clear()
        wo = w.node_tree.nodes.new("ShaderNodeOutputWorld")
        bg = w.node_tree.nodes.new("ShaderNodeBackground")
        bg.inputs["Strength"].default_value = 1.5
        te = w.node_tree.nodes.new("ShaderNodeTexEnvironment")
        # Construct linear float32 image directly in memory (Blender 5.2.2 EXR loader tags
        # loaded EXR as 'sRGB' which alters texel values, and changing colorspace after load wipes buffers).
        eimg = bpy.data.images.new("EnvLin", width=4, height=2, alpha=True, float_buffer=True)
        vals = [
            [0.4, 0.2, 0.1, 1.0], [0.1, 0.8, 0.2, 1.0], [0.9, 0.1, 0.1, 1.0], [0.2, 0.2, 0.9, 1.0],
            [0.8, 0.6, 0.2, 1.0], [0.2, 1.2, 0.6, 1.0], [1.6, 0.3, 0.2, 1.0], [0.3, 0.5, 1.4, 1.0],
        ]
        eimg.pixels[:] = [c for px in vals for c in px]
        te.image = eimg
        w.node_tree.links.new(te.outputs["Color"], bg.inputs["Color"])
        w.node_tree.links.new(bg.outputs["Background"], wo.inputs["Surface"])
        bpy.ops.object.camera_add(location=(0, -6, 0))
        cam = bpy.context.active_object
        cam.rotation_euler = (mathutils.Vector((0, 2, 0.6)) - cam.location).to_track_quat('-Z', 'Y').to_euler()
        sc.camera = cam
        sc.render.filepath = out_path
        bpy.ops.render.render(write_still=True)
        px = bpy.data.images.load(out_path).pixels[:]
        # Top-down AETHER row 8 == Blender bottom-up row 7 (16 - 1 - 8).
        idx = (7 * 16 + 8) * 4
        return [float(px[idx]), float(px[idx + 1]), float(px[idx + 2])]
    w.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.0
    bpy.ops.object.camera_add(location=(0, -6, 0), rotation=(1.5707963, 0, 0))
    sc.camera = bpy.context.active_object
    sd = (0, -0.8660254, 0.5) if kind == "coat_normal" else (0.25, -0.9682458, 0.0)
    ld = bpy.data.lights.new("Sun", type='SUN'); ld.energy = 3.1415927; ld.angle = 0.0
    lo = bpy.data.objects.new("Sun", ld); bpy.context.collection.objects.link(lo)
    lo.rotation_euler = mathutils.Vector(sd).to_track_quat('Z', 'Y').to_euler()
    bpy.ops.mesh.primitive_plane_add(size=20.0, location=(0, 2, 0), rotation=(1.5707963, 0, 0))
    o = bpy.context.active_object
    m = bpy.data.materials.new("M"); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    p = nt.nodes.new("ShaderNodeBsdfPrincipled")
    if kind == "coat_normal":
        p.inputs["Base Color"].default_value = (0.0, 0.0, 0.0, 1.0)
        p.inputs["Roughness"].default_value = 1.0
        p.inputs["Specular IOR Level"].default_value = 0.0
        p.inputs["Coat Weight"].default_value = 1.0
        p.inputs["Coat Roughness"].default_value = 0.25
        cn = nt.nodes.new("ShaderNodeCombineXYZ")
        cn.inputs["X"].default_value = 0.0
        cn.inputs["Y"].default_value = -0.9659258
        cn.inputs["Z"].default_value = 0.25881904
        nt.links.new(cn.outputs["Vector"], p.inputs["Coat Normal"])
    else:
        p.inputs["Base Color"].default_value = (0.9, 0.8, 0.7, 1.0)
        p.inputs["Metallic"].default_value = 1.0
        p.inputs["Roughness"].default_value = 0.4
        p.inputs["Anisotropic"].default_value = 0.8
        tg = nt.nodes.new("ShaderNodeCombineXYZ")
        tg.inputs["X"].default_value = 0.0
        tg.inputs["Y"].default_value = 0.0
        tg.inputs["Z"].default_value = 1.0
        nt.links.new(tg.outputs["Vector"], p.inputs["Tangent"])
    nt.links.new(p.outputs["BSDF"], out.inputs["Surface"])
    o.data.materials.append(m)
    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    px = bpy.data.images.load(out_path).pixels[:]
    idx = (7 * 16 + 8) * 4
    return [float(px[idx]), float(px[idx + 1]), float(px[idx + 2])]

env_p = rf"{td}\env.exr"
make_env_img(env_p)
keys = ("hdri_bg", "coat_normal", "aniso_tangent")
res = {{k: render_case(rf"{td}\{{k}}.exr", k, env_p) for k in keys}}
print("BL_W178:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W178:")][0]
        bl_data = json.loads(bl_line.split("BL_W178:", 1)[1])

        ae_data = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave178_cycles_env_32", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())

        checks = []
        for k, tol in [
            ("hdri_bg", 0.01),
            ("coat_normal", 0.03),
            ("aniso_tangent", 0.08),
        ]:
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            checks.append({"name": f"cycles_vulkan_{k}", "passed": err < tol, "max_err": err, "tol": tol, "blender": bl_data[k], "aether": ae_data[k]})
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {"wave": 178, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": failed, "checks": checks}
        out_p = os.path.join(ROOT, "mapping", "wave178_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
