"""Wave 194 differential verification against Blender 5.2.2 LTS Cycles (float32 EXR, BOX filter):
Exact Multi-GGX rough glass energy preservation using Apache-2.0 shader.tables 3D LUTs
(`ggx_glass_E`, `ggx_glass_Eavg`, `ggx_glass_inv_E`, `ggx_glass_inv_Eavg`):
1) Frosted Principled BSDF glass slab (roughness=0.7, IOR=1.5)
2) Frosted BsdfGlass slab (roughness=0.75, tinted [0.7,0.9,0.8], IOR=1.5)
3) Frosted Thin Wall glass pane (roughness=0.7, IOR=1.5)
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
    with tempfile.TemporaryDirectory(prefix="_w194_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json

def render_case(out_path, kind):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 4096
    sc.cycles.use_adaptive_sampling = False
    sc.cycles.max_bounces = 12
    sc.cycles.transmission_bounces = 12
    sc.cycles.glossy_bounces = 12
    sc.cycles.use_denoising = False
    sc.cycles.pixel_filter_type = 'BOX'
    sc.cycles.filter_width = 1.0
    sc.render.resolution_x = 16
    sc.render.resolution_y = 16
    sc.render.image_settings.file_format = 'OPEN_EXR'
    sc.render.image_settings.color_depth = '32'
    sc.view_settings.view_transform = 'Raw'
    w = bpy.data.worlds.new("W"); w.use_nodes = True; sc.world = w
    bg = w.node_tree.nodes["Background"]
    bg.inputs["Color"].default_value = (0.6, 0.75, 1.0, 1.0)
    bg.inputs["Strength"].default_value = 1.0
    bpy.ops.object.camera_add(location=(0, -4, 0), rotation=(1.5707963, 0, 0))
    sc.camera = bpy.context.active_object

    if kind == 'frosted_thin_wall_07':
        bpy.ops.mesh.primitive_plane_add(size=40.0, location=(0, 0, 0), rotation=(1.5707963, 0, 0))
        obj = bpy.context.active_object
    else:
        bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0, 0.5, 0))
        obj = bpy.context.active_object
        obj.scale = (8.0, 1.0, 8.0)

    mp = bpy.data.materials.new("M"); mp.use_nodes = True; nt = mp.node_tree; nt.nodes.clear()
    om = nt.nodes.new("ShaderNodeOutputMaterial")
    if kind == 'frosted_bsdf_glass_075':
        g = nt.nodes.new("ShaderNodeBsdfGlass")
        g.distribution = 'MULTI_GGX'
        g.inputs["Color"].default_value = (0.7, 0.9, 0.8, 1.0)
        g.inputs["Roughness"].default_value = 0.75
        g.inputs["IOR"].default_value = 1.5
        nt.links.new(g.outputs["BSDF"], om.inputs["Surface"])
    else:
        p = nt.nodes.new("ShaderNodeBsdfPrincipled")
        p.distribution = 'MULTI_GGX'
        p.inputs["Base Color"].default_value = (0.9, 0.85, 0.95, 1.0) if kind == 'frosted_principled_07' else (0.85, 0.9, 0.95, 1.0)
        p.inputs["Roughness"].default_value = 0.7
        p.inputs["Transmission Weight"].default_value = 1.0
        p.inputs["IOR"].default_value = 1.5
        if kind == 'frosted_thin_wall_07' and "Thin Wall" in p.inputs:
            p.inputs["Thin Wall"].default_value = True
        nt.links.new(p.outputs["BSDF"], om.inputs["Surface"])
    obj.data.materials.append(mp)

    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    px = bpy.data.images.load(out_path).pixels[:]
    s = [0.0, 0.0, 0.0]
    for y in range(6, 10):
        for x in range(6, 10):
            idx = (y * 16 + x) * 4
            s[0] += float(px[idx])
            s[1] += float(px[idx + 1])
            s[2] += float(px[idx + 2])
    return [s[0] / 16.0, s[1] / 16.0, s[2] / 16.0]

keys = ("frosted_principled_07", "frosted_bsdf_glass_075", "frosted_thin_wall_07")
res = {{k: render_case(rf"{td}\{{k}}.exr", k) for k in keys}}
print("BL_W194:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W194:")][0]
        bl_data = json.loads(bl_line.split("BL_W194:", 1)[1])

        ae_data = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave194_cycles_multiggx_glass", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())

        checks = []
        for k, tol in [
            ("frosted_principled_07", 0.01),
            ("frosted_bsdf_glass_075", 0.01),
            ("frosted_thin_wall_07", 0.01),
        ]:
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            checks.append({"name": f"cycles_vulkan_{k}", "passed": err < tol, "max_err": err, "tol": tol, "blender": bl_data[k], "aether": ae_data[k]})
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {"wave": 194, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": failed, "checks": checks}
        out_p = os.path.join(ROOT, "mapping", "wave194_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
