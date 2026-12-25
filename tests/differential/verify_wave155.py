"""Wave 155 differential verification against Blender 5.2.2 LTS:
1) Animated Alembic Xform (.vals 4x4 f64 matrix track) over frames 1..=5 -> pure-Rust import_alembic_ogawa_xforms
2) Cycles float32 EXR vs AETHER Vulkan GPU render_gpu_shader_trees_hdr:
   - Pure Emission shader ([0.25, 0.5, 1.0] * 2.0 => [0.5, 1.0, 2.0])
   - Homogeneous VolumeAbsorption slab (color=[0.2, 0.5, 0.8], density=0.7, thickness=2.0m over white Emission [1,1,1])
(Plus bake_from_scene_tris Vulkan test verified via cargo test -p aether_render --all-features.)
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
    with tempfile.TemporaryDirectory(prefix="_w155_", dir=tmp_dir) as td:
        abc_p = os.path.join(td, "xform.abc")
        em_exr = os.path.join(td, "em.exr")
        vol_exr = os.path.join(td, "vol.exr")
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json
bpy.ops.wm.read_factory_settings(use_empty=True)
sc = bpy.context.scene
sc.frame_start = 1
sc.frame_end = 5
bpy.ops.mesh.primitive_cube_add(size=1.0)
c = bpy.context.active_object
c.location = (0.0, 0.0, 0.0)
c.keyframe_insert("location", frame=1)
c.location = (4.0, -2.0, 6.0)
c.keyframe_insert("location", frame=5)
bl_locs = []
for fr in range(1, 6):
    sc.frame_set(fr)
    bl_locs.append([float(v) for v in c.matrix_world.translation])
bpy.ops.wm.alembic_export(filepath=r"{abc_p}", start=1, end=5, selected=True)

def render_center(out_path, use_vol):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 16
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
    em.inputs["Color"].default_value = (1.0, 1.0, 1.0, 1.0) if use_vol else (0.25, 0.5, 1.0, 1.0)
    em.inputs["Strength"].default_value = 1.0 if use_vol else 2.0
    nt.links.new(em.outputs["Emission"], out.inputs["Surface"])
    bg.data.materials.append(bm)
    if use_vol:
        # 2.0m thick slab centered at y=0 (spans y=-1..+1)
        bpy.ops.mesh.primitive_cube_add(size=2.0, location=(0, 0, 0))
        cube = bpy.context.active_object
        cube.scale = (2.0, 1.0, 2.0)
        vm = bpy.data.materials.new("Vol")
        vm.use_nodes = True
        vnt = vm.node_tree
        vnt.nodes.clear()
        vout = vnt.nodes.new("ShaderNodeOutputMaterial")
        va = vnt.nodes.new("ShaderNodeVolumeAbsorption")
        va.inputs["Color"].default_value = (0.2, 0.5, 0.8, 1.0)
        va.inputs["Density"].default_value = 0.7
        vnt.links.new(va.outputs["Volume"], vout.inputs["Volume"])
        cube.data.materials.append(vm)
    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    img = bpy.data.images.load(out_path)
    px = img.pixels[:]
    idx = (8 * 16 + 8) * 4
    return [float(px[idx]), float(px[idx + 1]), float(px[idx + 2])]

em_rgb = render_center(r"{em_exr}", False)
vol_rgb = render_center(r"{vol_exr}", True)
print("BL_W155:" + json.dumps({{"locs": bl_locs, "em_rgb": em_rgb, "vol_rgb": vol_rgb}}))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W155:")][0]
        bl_data = json.loads(line.split("BL_W155:", 1)[1])

        abc_rs = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_io", "--example", "wave155_abc_xform", "--quiet", "--", abc_p],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())
        # Compare 5 frames of translation
        xerr = 999.0
        if abc_rs["tracks"] >= 1 and len(abc_rs["translations"][0]) == 5:
            xerr = max(
                abs(abc_rs["translations"][0][f][k] - bl_data["locs"][f][k])
                for f in range(5) for k in range(3)
            )
        c_abc = xerr < 1e-5

        ae_rs = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave155_cycles_cmp", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())
        em_err = max(abs(ae_rs["em_rgb"][k] - bl_data["em_rgb"][k]) for k in range(3))
        vol_err = max(abs(ae_rs["vol_rgb"][k] - bl_data["vol_rgb"][k]) for k in range(3))

        checks = [
            {"name": "alembic_ogawa_xform_5frame_track", "passed": c_abc, "max_err": xerr, "blender": bl_data["locs"], "aether": abc_rs["translations"]},
            {"name": "cycles_vulkan_emission_linear_radiance", "passed": em_err < 1e-3, "max_err": em_err, "blender": bl_data["em_rgb"], "aether": ae_rs["em_rgb"]},
            {"name": "cycles_vulkan_volume_absorption_beer_lambert", "passed": vol_err < 0.02, "max_err": vol_err, "blender": bl_data["vol_rgb"], "aether": ae_rs["vol_rgb"]},
        ]
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {
            "wave": 155,
            "blender": "5.2.2 LTS d13f752e3b9c",
            "passed": passed,
            "failed": failed,
            "checks": checks,
        }
        out_p = os.path.join(ROOT, "mapping", "wave155_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
