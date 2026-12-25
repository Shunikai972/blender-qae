"""Wave 176 differential verification against Blender 5.2.2 LTS Cycles (float32 EXR, BOX filter):
1) Principled BSDF Thin Wall Subsurface backlit (anisotropy=0.4 -> 0.7 transmission weight)
2) Principled BSDF Thin Wall Subsurface frontlit (anisotropy=0.4 -> 0.3 reflection weight)
3) Principled BSDF RANDOM_WALK SSS with Subsurface Anisotropy=0.6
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
    with tempfile.TemporaryDirectory(prefix="_w176_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json, mathutils

def render_case(out_path, kind):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 4096 if kind.startswith("thin_wall") else 512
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
    sd = (0, 1, 0) if kind == "thin_wall_sss_backlit" else (0, -1, 0)
    ld = bpy.data.lights.new("Sun", type='SUN'); ld.energy = 3.1415927; ld.angle = 0.0
    lo = bpy.data.objects.new("Sun", ld); bpy.context.collection.objects.link(lo)
    lo.rotation_euler = mathutils.Vector(sd).to_track_quat('Z', 'Y').to_euler()

    if kind == "rw_sss_anisotropy":
        bpy.ops.mesh.primitive_cube_add(size=4.0, location=(0, 4, 0))
    else:
        bpy.ops.mesh.primitive_plane_add(size=20.0, location=(0, 2, 0), rotation=(1.5707963, 0, 0))
    o = bpy.context.active_object
    m = bpy.data.materials.new("M"); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    p = nt.nodes.new("ShaderNodeBsdfPrincipled")
    p.inputs["Roughness"].default_value = 1.0
    p.inputs["Specular IOR Level"].default_value = 0.0
    p.inputs["Subsurface Weight"].default_value = 1.0
    if kind == "rw_sss_anisotropy":
        p.inputs["Base Color"].default_value = (0.8, 0.35, 0.25, 1.0)
        p.inputs["Subsurface Scale"].default_value = 0.2
        p.inputs["Subsurface Radius"].default_value = (1.0, 1.0, 1.0)
        p.inputs["Subsurface Anisotropy"].default_value = 0.6
        p.inputs["IOR"].default_value = 1.4
    else:
        p.inputs["Base Color"].default_value = (0.8, 0.5, 0.3, 1.0)
        p.inputs["Subsurface Anisotropy"].default_value = 0.4
        p.inputs["Thin Wall"].default_value = True
    nt.links.new(p.outputs["BSDF"], out.inputs["Surface"])
    o.data.materials.append(m)
    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    px = bpy.data.images.load(out_path).pixels[:]
    if kind.startswith("thin_wall"):
        # Uniform flat plane under directional sun: mean of central 8x8 patch removes stochastic
        # Diffuse/Translucent closure-selection noise without loosening tolerance (4096*64=262k spp).
        acc = [0.0, 0.0, 0.0]
        for r in range(4, 12):
            for c in range(4, 12):
                i = (r * 16 + c) * 4
                acc[0] += px[i]
                acc[1] += px[i + 1]
                acc[2] += px[i + 2]
        return [acc[0] / 64.0, acc[1] / 64.0, acc[2] / 64.0]
    idx = (8 * 16 + 8) * 4
    return [float(px[idx]), float(px[idx + 1]), float(px[idx + 2])]

keys = ("thin_wall_sss_backlit", "thin_wall_sss_frontlit", "rw_sss_anisotropy")
res = {{k: render_case(rf"{td}\{{k}}.exr", k) for k in keys}}
print("BL_W176:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W176:")][0]
        bl_data = json.loads(bl_line.split("BL_W176:", 1)[1])

        ae_data = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave176_cycles_thinwall", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())

        checks = []
        for k, tol in [
            ("thin_wall_sss_backlit", 0.005),
            ("thin_wall_sss_frontlit", 0.005),
            ("rw_sss_anisotropy", 0.06),
        ]:
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            checks.append({"name": f"cycles_vulkan_{k}", "passed": err < tol, "max_err": err, "tol": tol, "blender": bl_data[k], "aether": ae_data[k]})
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {"wave": 176, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": failed, "checks": checks}
        out_p = os.path.join(ROOT, "mapping", "wave176_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
