"""Wave 175 differential verification against Blender 5.2.2 LTS Cycles (float32 EXR, BOX filter):
1) POINT light hard shadow occlusion (occluder blocking floor hit -> exact black 0.0)
2) POINT light on Principled BSDF Metallic=1.0 Roughness=0.35 (GGX + F82 + Multi-GGX specular highlight)
3) Cornell-style 2-bounce indirect GI red color bleed from shaded wall under occluded POINT light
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
    with tempfile.TemporaryDirectory(prefix="_w175_", dir=tmp_dir) as td:
        ps = os.path.join(td, "gen.py")
        with open(ps, "w", encoding="utf-8") as f:
            f.write(rf"""
import bpy, json, mathutils

def make_matte(name, rgb):
    m = bpy.data.materials.new(name); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear()
    o = nt.nodes.new("ShaderNodeOutputMaterial")
    p = nt.nodes.new("ShaderNodeBsdfPrincipled")
    p.inputs["Base Color"].default_value = (*rgb, 1.0)
    p.inputs["Roughness"].default_value = 1.0
    p.inputs["Specular IOR Level"].default_value = 0.0
    nt.links.new(p.outputs["BSDF"], o.inputs["Surface"])
    return m

def render_case(out_path, kind):
    bpy.ops.wm.read_factory_settings(use_empty=True)
    sc = bpy.context.scene
    sc.render.engine = 'CYCLES'
    sc.cycles.device = 'CPU'
    sc.cycles.samples = 1024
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
    cam_pos = mathutils.Vector((0.0, -4.0, 4.0))
    cam_tgt = mathutils.Vector((0.0, 2.0, 0.0))
    bpy.ops.object.camera_add(location=cam_pos)
    cam = bpy.context.active_object
    cam.rotation_euler = (cam_tgt - cam_pos).to_track_quat('-Z', 'Y').to_euler()
    cam.data.angle_y = 0.6911112
    cam.data.sensor_fit = 'VERTICAL'
    sc.camera = cam

    bpy.ops.mesh.primitive_plane_add(size=20.0, location=(0.0, 2.0, 0.0))
    fl = bpy.context.active_object
    if kind == "point_hard_shadow":
        fl.data.materials.append(make_matte("F", (0.8, 0.8, 0.8)))
        bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0.5, 2.0, 1.5))
        occ = bpy.context.active_object; occ.scale = (1.5, 1.5, 0.4)
        occ.data.materials.append(make_matte("O", (0.2, 0.2, 0.2)))
        ld = bpy.data.lights.new("L", type='POINT'); ld.energy = 100.0; ld.color = (1.0, 0.9, 0.8); ld.shadow_soft_size = 0.0
        lo = bpy.data.objects.new("L", ld); lo.location = (1.0, 2.0, 3.0)
    elif kind == "point_metal_ggx_highlight":
        m = bpy.data.materials.new("M"); m.use_nodes = True; nt = m.node_tree; nt.nodes.clear()
        o = nt.nodes.new("ShaderNodeOutputMaterial")
        p = nt.nodes.new("ShaderNodeBsdfPrincipled")
        p.inputs["Base Color"].default_value = (0.9, 0.7, 0.3, 1.0)
        p.inputs["Metallic"].default_value = 1.0
        p.inputs["Roughness"].default_value = 0.35
        nt.links.new(p.outputs["BSDF"], o.inputs["Surface"])
        fl.data.materials.append(m)
        ld = bpy.data.lights.new("L", type='POINT'); ld.energy = 500.0; ld.color = (1.0, 1.0, 1.0); ld.shadow_soft_size = 0.0
        lo = bpy.data.objects.new("L", ld); lo.location = (0.0, 8.0, 4.0)
    else:
        fl.data.materials.append(make_matte("F", (0.9, 0.9, 0.9)))
        bpy.ops.mesh.primitive_plane_add(size=1.0, location=(-1.6, 2.0, 2.0), rotation=(0.0, 1.5707963, 0.0))
        rw = bpy.context.active_object; rw.scale = (4.0, 8.0, 1.0)
        rw.data.materials.append(make_matte("RW", (0.95, 0.05, 0.05)))
        bpy.ops.mesh.primitive_cube_add(size=1.0, location=(0.0, 2.0, 2.0))
        bl = bpy.context.active_object; bl.scale = (2.0, 4.0, 0.2)
        bl.data.materials.append(make_matte("BL", (0.1, 0.1, 0.1)))
        ld = bpy.data.lights.new("L", type='POINT'); ld.energy = 400.0; ld.color = (1.0, 1.0, 1.0); ld.shadow_soft_size = 0.0
        lo = bpy.data.objects.new("L", ld); lo.location = (0.0, 2.0, 3.5)
    bpy.context.collection.objects.link(lo)

    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    px = bpy.data.images.load(out_path).pixels[:]
    idx = (7 * 16 + 8) * 4
    return [float(px[idx]), float(px[idx + 1]), float(px[idx + 2])]

keys = ("point_hard_shadow", "point_metal_ggx_highlight", "cornell_red_color_bleed")
res = {{k: render_case(rf"{td}\{{k}}.exr", k) for k in keys}}
print("BL_W175:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W175:")][0]
        bl_data = json.loads(bl_line.split("BL_W175:", 1)[1])

        ae_data = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave175_cycles_gi", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())

        checks = []
        for k, tol, is_rel in [
            ("point_hard_shadow", 0.005, False),
            ("point_metal_ggx_highlight", 0.02, True),
            ("cornell_red_color_bleed", 0.04, False),
        ]:
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            rel = max(abs(ae_data[k][i] - bl_data[k][i]) / max(abs(bl_data[k][i]), 1e-6) for i in range(3))
            metric = rel if is_rel else err
            checks.append({
                "name": f"cycles_vulkan_{k}",
                "passed": metric < tol,
                "max_err": err,
                "max_rel_err": rel,
                "tol": tol,
                "tol_kind": "relative" if is_rel else "absolute",
                "blender": bl_data[k],
                "aether": ae_data[k],
            })
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {"wave": 175, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": failed, "checks": checks}
        out_p = os.path.join(ROOT, "mapping", "wave175_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
