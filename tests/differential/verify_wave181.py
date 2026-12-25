"""Wave 181 differential verification against Blender 5.2.2 LTS Cycles (float32 EXR, BOX filter):
1) Uniform HDRI world irradiance with 2D CDF + Veach MIS (exact energy conservation, no double-count)
2) Bright HDRI sun hotspot (8x4, [24,18,10]) lighting a matte floor via MIS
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
    with tempfile.TemporaryDirectory(prefix="_w181_", dir=tmp_dir) as td:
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
    w.node_tree.nodes.clear()
    wo = w.node_tree.nodes.new("ShaderNodeOutputWorld")
    bg = w.node_tree.nodes.new("ShaderNodeBackground"); bg.inputs["Strength"].default_value = 1.0
    te = w.node_tree.nodes.new("ShaderNodeTexEnvironment")
    te.interpolation = 'Closest'
    if kind == "env_uniform_mis":
        eimg = bpy.data.images.new("EU", width=4, height=2, alpha=True, float_buffer=True)
        eimg.pixels[:] = [0.6, 0.4, 0.25, 1.0] * 8
    else:
        eimg = bpy.data.images.new("EH", width=8, height=4, alpha=True, float_buffer=True)
        vals = [[0.05, 0.08, 0.12, 1.0]] * 32
        vals[3 * 8 + 2] = [24.0, 18.0, 10.0, 1.0]
        eimg.pixels[:] = [c for px in vals for c in px]
    te.image = eimg
    w.node_tree.links.new(te.outputs["Color"], bg.inputs["Color"])
    w.node_tree.links.new(bg.outputs["Background"], wo.inputs["Surface"])

    bpy.ops.object.camera_add(location=(0, -4, 4))
    cam = bpy.context.active_object
    cam.rotation_euler = (mathutils.Vector((0, 0, 0)) - cam.location).to_track_quat('-Z', 'Y').to_euler()
    sc.camera = cam
    bpy.ops.mesh.primitive_plane_add(size=20.0, location=(0, 0, 0))
    o = bpy.context.active_object
    m = bpy.data.materials.new("M"); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial"); p = nt.nodes.new("ShaderNodeBsdfPrincipled")
    p.inputs["Base Color"].default_value = (0.8, 0.8, 0.8, 1.0)
    p.inputs["Roughness"].default_value = 1.0
    p.inputs["Specular IOR Level"].default_value = 0.0
    nt.links.new(p.outputs["BSDF"], out.inputs["Surface"]); o.data.materials.append(m)
    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    px = bpy.data.images.load(out_path).pixels[:]
    idx = (7 * 16 + 8) * 4
    return [float(px[idx]), float(px[idx + 1]), float(px[idx + 2])]

keys = ("env_uniform_mis", "env_hotspot_mis")
res = {{k: render_case(rf"{td}\{{k}}.exr", k) for k in keys}}
print("BL_W181:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W181:")][0]
        bl_data = json.loads(bl_line.split("BL_W181:", 1)[1])

        ae_data = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave181_cycles_env_mis", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())

        checks = []
        for k, tol in [
            ("env_uniform_mis", 0.025),
            ("env_hotspot_mis", 0.08),
        ]:
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            checks.append({"name": f"cycles_vulkan_{k}", "passed": err < tol, "max_err": err, "tol": tol, "blender": bl_data[k], "aether": ae_data[k]})
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {"wave": 181, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": failed, "checks": checks}
        out_p = os.path.join(ROOT, "mapping", "wave181_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
