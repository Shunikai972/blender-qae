"""Wave 161 differential verification against Blender 5.2.2 LTS Cycles (float32 EXR, black world, head-on Sun):
Checks BsdfSheen, BsdfToon (head-on & grazing), BsdfAnisotropic, BsdfHair, SubsurfaceScattering.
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
    with tempfile.TemporaryDirectory(prefix="_w161_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json, mathutils

def render_case(out_path, kind):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 64
    sc.cycles.max_bounces = 4
    sc.cycles.use_denoising = False
    sc.render.resolution_x = 16
    sc.render.resolution_y = 16
    sc.render.resolution_percentage = 100
    sc.render.image_settings.file_format = 'OPEN_EXR'
    sc.render.image_settings.color_depth = '32'
    sc.view_settings.view_transform = 'Raw'
    w = bpy.data.worlds.new("W")
    w.use_nodes = True
    sc.world = w
    w.node_tree.nodes["Background"].inputs["Color"].default_value = (0, 0, 0, 1)
    w.node_tree.nodes["Background"].inputs["Strength"].default_value = 0.0
    bpy.ops.object.camera_add(location=(0, -6, 0), rotation=(1.5707963, 0, 0))
    cam = bpy.context.active_object
    cam.data.lens = 50
    sc.camera = cam

    # Sun light shining toward +Y (light vector L = (0, -1, 0), or 60 deg off for toon_grazing)
    ld = bpy.data.lights.new("Sun", type='SUN')
    ld.energy = 3.1415927
    ld.angle = 0.0
    lo = bpy.data.objects.new("Sun", ld)
    bpy.context.collection.objects.link(lo)
    if kind == "toon_grazing":
        lvec = mathutils.Vector((0.8660254, -0.5, 0.0)).normalized()
    else:
        lvec = mathutils.Vector((0.0, -1.0, 0.0))
    # Sun emits along local -Z, so align local +Z with lvec (toward sun).
    lo.rotation_euler = lvec.to_track_quat('Z', 'Y').to_euler()

    bpy.ops.mesh.primitive_plane_add(size=10, location=(0, 2, 0), rotation=(1.5707963, 0, 0))
    p = bpy.context.active_object
    m = bpy.data.materials.new("M")
    m.use_nodes = True
    nt = m.node_tree; nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    if kind == "sheen":
        n = nt.nodes.new("ShaderNodeBsdfSheen")
        n.inputs["Color"].default_value = (0.8, 0.5, 0.3, 1.0)
        n.inputs["Roughness"].default_value = 0.5
        nt.links.new(n.outputs["BSDF"], out.inputs["Surface"])
    elif kind in ("toon", "toon_grazing"):
        n = nt.nodes.new("ShaderNodeBsdfToon")
        n.component = 'DIFFUSE'
        n.inputs["Color"].default_value = (0.8, 0.4, 0.2, 1.0)
        n.inputs["Size"].default_value = 0.5 if kind == "toon" else 0.2
        n.inputs["Smooth"].default_value = 0.0
        nt.links.new(n.outputs["BSDF"], out.inputs["Surface"])
    elif kind == "anisotropic":
        n = nt.nodes.new("ShaderNodeBsdfAnisotropic")
        n.inputs["Color"].default_value = (0.8, 0.6, 0.4, 1.0)
        n.inputs["Roughness"].default_value = 0.4
        n.inputs["Anisotropy"].default_value = 0.5
        t = nt.nodes.new("ShaderNodeTangent")
        t.direction_type = 'UV_MAP'
        nt.links.new(t.outputs["Tangent"], n.inputs["Tangent"])
        nt.links.new(n.outputs["BSDF"], out.inputs["Surface"])
    elif kind == "hair":
        n = nt.nodes.new("ShaderNodeBsdfHair")
        n.component = 'Reflection'
        n.inputs["Color"].default_value = (0.6, 0.3, 0.1, 1.0)
        n.inputs["Offset"].default_value = 0.0
        n.inputs["RoughnessU"].default_value = 0.1
        n.inputs["RoughnessV"].default_value = 1.0
        nt.links.new(n.outputs["BSDF"], out.inputs["Surface"])
    elif kind == "sss":
        n = nt.nodes.new("ShaderNodeSubsurfaceScattering")
        n.falloff = 'BURLEY'
        n.inputs["Color"].default_value = (0.8, 0.3, 0.2, 1.0)
        n.inputs["Scale"].default_value = 0.1
        n.inputs["Radius"].default_value = (1.0, 1.0, 1.0)
        nt.links.new(n.outputs["BSSRDF"], out.inputs["Surface"])
    p.data.materials.append(m)

    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    img = bpy.data.images.load(out_path)
    px = img.pixels[:]
    idx = (8 * 16 + 8) * 4
    return [float(px[idx]), float(px[idx + 1]), float(px[idx + 2])]

cases = ["sheen", "toon", "toon_grazing", "anisotropic", "hair", "sss"]
res = {{c: render_case(rf"{td}\{{c}}.exr", c) for c in cases}}
print("BL_W161:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W161:")][0]
        bl_data = json.loads(bl_line.split("BL_W161:", 1)[1])

        ae_data = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave161_cycles_closures", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())

        tols = {
            "sheen": 0.002,
            "toon": 0.01,
            "toon_grazing": 1e-6,
            "anisotropic": 0.08,
            "hair": 0.04,
            "sss": 0.01,
        }
        checks = []
        for k, tol in tols.items():
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            checks.append({
                "name": f"cycles_vulkan_{k}",
                "passed": err < tol,
                "max_err": err,
                "tol": tol,
                "blender": bl_data[k],
                "aether": ae_data[k],
            })
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {"wave": 161, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": failed, "checks": checks}
        out_p = os.path.join(ROOT, "mapping", "wave161_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
