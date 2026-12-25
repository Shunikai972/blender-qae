"""Wave 156 differential verification against Blender 5.2.2 LTS:
1) Cycles float32 EXR vs AETHER Vulkan GPU render_gpu_shader_trees_hdr:
   - VolumeScatter transmittance (density=0.5, thickness=2.0m over white [1,1,1])
   - BsdfRefraction (IOR=1.5, white)
   - BsdfGlass (IOR=1.5, roughness=0.0, white)
2) Alembic Ogawa 3D NURBS curve with non-uniform weights [1.0, 2.5, 0.5, 1.0].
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
    with tempfile.TemporaryDirectory(prefix="_w156_", dir=tmp_dir) as td:
        abc_nurbs = os.path.join(td, "nurbs.abc")
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json

def render_case(out_path, kind):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 64
    sc.cycles.max_bounces = 8
    sc.cycles.transmission_bounces = 8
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
    bpy.ops.mesh.primitive_plane_add(size=10, location=(0, 2, 0), rotation=(1.5707963, 0, 0))
    bg = bpy.context.active_object
    bm = bpy.data.materials.new("Em")
    bm.use_nodes = True
    nt = bm.node_tree
    nt.nodes.clear()
    out = nt.nodes.new("ShaderNodeOutputMaterial")
    em = nt.nodes.new("ShaderNodeEmission")
    em.inputs["Color"].default_value = (1.0, 1.0, 1.0, 1.0)
    em.inputs["Strength"].default_value = 1.0
    nt.links.new(em.outputs["Emission"], out.inputs["Surface"])
    bg.data.materials.append(bm)
    bpy.ops.mesh.primitive_cube_add(size=2.0, location=(0, 0, 0))
    cube = bpy.context.active_object
    cube.scale = (2.0, 1.0, 2.0)
    sm = bpy.data.materials.new("Slab")
    sm.use_nodes = True
    snt = sm.node_tree
    snt.nodes.clear()
    sout = snt.nodes.new("ShaderNodeOutputMaterial")
    if kind == "vol_scatter":
        n = snt.nodes.new("ShaderNodeVolumeScatter")
        n.inputs["Color"].default_value = (1.0, 1.0, 1.0, 1.0)
        n.inputs["Density"].default_value = 0.5
        snt.links.new(n.outputs["Volume"], sout.inputs["Volume"])
    elif kind == "refraction":
        n = snt.nodes.new("ShaderNodeBsdfRefraction")
        n.inputs["Color"].default_value = (1.0, 1.0, 1.0, 1.0)
        n.inputs["Roughness"].default_value = 0.0
        n.inputs["IOR"].default_value = 1.5
        snt.links.new(n.outputs["BSDF"], sout.inputs["Surface"])
    else:
        n = snt.nodes.new("ShaderNodeBsdfGlass")
        n.inputs["Color"].default_value = (1.0, 1.0, 1.0, 1.0)
        n.inputs["Roughness"].default_value = 0.0
        n.inputs["IOR"].default_value = 1.5
        snt.links.new(n.outputs["BSDF"], sout.inputs["Surface"])
    cube.data.materials.append(sm)
    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    img = bpy.data.images.load(out_path)
    px = img.pixels[:]
    idx = (8 * 16 + 8) * 4
    return [float(px[idx]), float(px[idx + 1]), float(px[idx + 2])]

vs = render_case(r"{os.path.join(td, 'vs.exr')}", "vol_scatter")
rf = render_case(r"{os.path.join(td, 'rf.exr')}", "refraction")
gl = render_case(r"{os.path.join(td, 'gl.exr')}", "glass")

bpy.ops.wm.read_factory_settings(use_empty=True)
cd = bpy.data.curves.new("NurbsC", type='CURVE')
cd.dimensions = '3D'
sp = cd.splines.new('NURBS')
sp.points.add(3)
pts = [(0, 0, 0, 1.0), (1, 2, 0, 2.5), (2, 1, 1, 0.5), (3, 0, 2, 1.0)]
for i, co in enumerate(pts):
    sp.points[i].co = co
sp.order_u = 3
sp.use_endpoint_u = True
co = bpy.data.objects.new("NurbsObj", cd)
bpy.context.collection.objects.link(co)
co.select_set(True)
bpy.context.view_layer.objects.active = co
bpy.ops.wm.alembic_export(filepath=r"{abc_nurbs}", start=1, end=1, selected=True)
print("BL_W156:" + json.dumps({{"vol_scatter": vs, "refraction": rf, "glass": gl}}))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W156:")][0]
        bl_data = json.loads(bl_line.split("BL_W156:", 1)[1])

        ae_data = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave156_cycles_bsdf", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())
        abc_n = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_io", "--example", "wave154_abc_seq", "--quiet", "--", abc_nurbs],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())

        vs_err = max(abs(ae_data["vol_scatter"][k] - bl_data["vol_scatter"][k]) for k in range(3))
        rf_err = max(abs(ae_data["refraction"][k] - bl_data["refraction"][k]) for k in range(3))
        gl_err = max(abs(ae_data["glass"][k] - bl_data["glass"][k]) for k in range(3))
        expected_w = [1.0, 2.5, 0.5, 1.0]
        nurbs_ok = (abc_n["curve_seqs"] == 1
                    and abc_n["curve_nverts"] == [4]
                    and len(abc_n["curve_weights"]) == 4
                    and max(abs(abc_n["curve_weights"][i] - expected_w[i]) for i in range(4)) < 1e-5)

        checks = [
            {"name": "cycles_vulkan_volume_scatter_transmittance", "passed": vs_err < 0.25, "max_err": vs_err, "blender": bl_data["vol_scatter"], "aether": ae_data["vol_scatter"]},
            {"name": "cycles_vulkan_bsdf_refraction_ior15", "passed": rf_err < 0.05, "max_err": rf_err, "blender": bl_data["refraction"], "aether": ae_data["refraction"]},
            {"name": "cycles_vulkan_bsdf_glass_ior15", "passed": gl_err < 0.15, "max_err": gl_err, "blender": bl_data["glass"], "aether": ae_data["glass"]},
            {"name": "alembic_ogawa_nurbs_curve_weights", "passed": nurbs_ok, "observed": abc_n},
        ]
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {
            "wave": 156,
            "blender": "5.2.2 LTS d13f752e3b9c",
            "passed": passed,
            "failed": failed,
            "checks": checks,
        }
        out_p = os.path.join(ROOT, "mapping", "wave156_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
