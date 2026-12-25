"""Wave 164 differential verification: real Monte Carlo RANDOM_WALK SSS (Henyey-Greenstein g=0.0, g=0.5)
against Blender 5.2.2 LTS Cycles float32 EXR on a closed 4m cube (IOR=1.4, Scale=0.1, Color=[0.8, 0.3, 0.2]).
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
    with tempfile.TemporaryDirectory(prefix="_w164_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json, mathutils

def render_case(out_path, g):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 256
    sc.cycles.max_bounces = 4
    sc.cycles.use_denoising = False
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
    bpy.ops.mesh.primitive_cube_add(size=4.0, location=(0, 4, 0))
    o = bpy.context.active_object
    m = bpy.data.materials.new("M"); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    s = nt.nodes.new("ShaderNodeSubsurfaceScattering")
    s.falloff = 'RANDOM_WALK'
    s.inputs["Color"].default_value = (0.8, 0.3, 0.2, 1.0)
    s.inputs["Scale"].default_value = 0.1
    s.inputs["Radius"].default_value = (1.0, 1.0, 1.0)
    s.inputs["IOR"].default_value = 1.4
    s.inputs["Anisotropy"].default_value = g
    nt.links.new(s.outputs["BSSRDF"], out.inputs["Surface"])
    o.data.materials.append(m)
    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    px = bpy.data.images.load(out_path).pixels[:]
    idx = (8 * 16 + 8) * 4
    return [float(px[idx]), float(px[idx + 1]), float(px[idx + 2])]

res = {{
    "rw_g0": render_case(r"{os.path.join(td, 'g0.exr')}", 0.0),
    "rw_g5": render_case(r"{os.path.join(td, 'g5.exr')}", 0.5),
}}
print("BL_W164:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W164:")][0]
        bl_data = json.loads(bl_line.split("BL_W164:", 1)[1])

        ae_data = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave164_cycles_rw_sss", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())

        checks = []
        for k, tol in [("rw_g0", 0.08), ("rw_g5", 0.08)]:
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            checks.append({"name": f"cycles_vulkan_sss_{k}", "passed": err < tol, "max_err": err, "tol": tol, "blender": bl_data[k], "aether": ae_data[k]})
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {"wave": 164, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": failed, "checks": checks}
        out_p = os.path.join(ROOT, "mapping", "wave164_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
