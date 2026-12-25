"""Wave 169 differential verification against Blender 5.2.2 LTS Cycles (float32 EXR, BOX filter):
1) Small area emitter (0.5m x 0.5m, strength 40) over matte Principled BSDF floor (Veach MIS balance heuristic)
2) Large close emissive panel (6m x 6m, strength 3) over BsdfDiffuse floor (verifies w_nee + w_bsdf = 1, zero double-counting)
3) Overhead emissive panel (2m x 2m, strength 12) over rough Oren-Nayar Principled BSDF floor (Diffuse Roughness = 1.0)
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
    with tempfile.TemporaryDirectory(prefix="_w169_", dir=tmp_dir) as td:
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
    cam_pos = mathutils.Vector((0.0, -3.0, 1.5))
    cam_tgt = mathutils.Vector((0.0, 2.0, -1.0))
    bpy.ops.object.camera_add(location=cam_pos)
    cam = bpy.context.active_object
    cam.rotation_euler = (cam_tgt - cam_pos).to_track_quat('-Z', 'Y').to_euler()
    cam.data.angle_y = 0.6911112
    cam.data.sensor_fit = 'VERTICAL'
    sc.camera = cam

    bpy.ops.mesh.primitive_plane_add(size=16.0, location=(0.0, 2.0, -1.0))
    fl = bpy.context.active_object
    mf = bpy.data.materials.new("MF"); mf.use_nodes = True; ntf = mf.node_tree; ntf.nodes.clear()
    of = ntf.nodes.new("ShaderNodeOutputMaterial")
    if kind == "mis_small_area_emitter":
        p = ntf.nodes.new("ShaderNodeBsdfPrincipled")
        p.inputs["Base Color"].default_value = (0.7, 0.5, 0.3, 1.0)
        p.inputs["Roughness"].default_value = 1.0
        p.inputs["Specular IOR Level"].default_value = 0.0
        ntf.links.new(p.outputs["BSDF"], of.inputs["Surface"])
        size_l, z_l, em_c, em_s = 0.5, 2.5, (1.0, 0.8, 0.5, 1.0), 40.0
    elif kind == "mis_large_panel_balance":
        d = ntf.nodes.new("ShaderNodeBsdfDiffuse")
        d.inputs["Color"].default_value = (0.6, 0.6, 0.6, 1.0)
        d.inputs["Roughness"].default_value = 0.0
        ntf.links.new(d.outputs["BSDF"], of.inputs["Surface"])
        size_l, z_l, em_c, em_s = 6.0, 1.5, (0.8, 0.9, 1.0, 1.0), 3.0
    else:
        p = ntf.nodes.new("ShaderNodeBsdfPrincipled")
        p.inputs["Base Color"].default_value = (0.75, 0.45, 0.25, 1.0)
        p.inputs["Roughness"].default_value = 1.0
        p.inputs["Specular IOR Level"].default_value = 0.0
        p.inputs["Diffuse Roughness"].default_value = 1.0
        ntf.links.new(p.outputs["BSDF"], of.inputs["Surface"])
        size_l, z_l, em_c, em_s = 2.0, 2.0, (1.0, 0.9, 0.8, 1.0), 12.0
    fl.data.materials.append(mf)

    bpy.ops.mesh.primitive_plane_add(size=size_l, location=(0.0, 2.0, z_l))
    lt = bpy.context.active_object
    ml = bpy.data.materials.new("ML"); ml.use_nodes = True; ntl = ml.node_tree; ntl.nodes.clear()
    ol = ntl.nodes.new("ShaderNodeOutputMaterial")
    em = ntl.nodes.new("ShaderNodeEmission")
    em.inputs["Color"].default_value = em_c
    em.inputs["Strength"].default_value = em_s
    ntl.links.new(em.outputs["Emission"], ol.inputs["Surface"])
    lt.data.materials.append(ml)

    sc.render.filepath = out_path
    bpy.ops.render.render(write_still=True)
    px = bpy.data.images.load(out_path).pixels[:]
    # Blender bottom-up row 7 matches AETHER top-down row 8
    idx = (7 * 16 + 8) * 4
    return [float(px[idx]), float(px[idx + 1]), float(px[idx + 2])]

keys = ("mis_small_area_emitter", "mis_large_panel_balance", "mis_oren_nayar_area_light")
res = {{k: render_case(rf"{td}\{{k}}.exr", k) for k in keys}}
print("BL_W169:" + json.dumps(res))
""")
        bl = subprocess.run([BLENDER, "--background", "--factory-startup", "--python", ps],
                            check=True, capture_output=True, text=True)
        bl_line = [l for l in bl.stdout.splitlines() if l.startswith("BL_W169:")][0]
        bl_data = json.loads(bl_line.split("BL_W169:", 1)[1])

        ae_data = json.loads(subprocess.run(
            ["cargo", "run", "-p", "aether_render", "--all-features", "--example", "wave169_cycles_mis", "--quiet"],
            cwd=ROOT, check=True, capture_output=True, text=True,
        ).stdout.strip())

        checks = []
        for k, tol in [
            ("mis_small_area_emitter", 0.03),
            ("mis_large_panel_balance", 0.08),
            ("mis_oren_nayar_area_light", 0.06),
        ]:
            err = max(abs(ae_data[k][i] - bl_data[k][i]) for i in range(3))
            checks.append({"name": f"cycles_vulkan_{k}", "passed": err < tol, "max_err": err, "tol": tol, "blender": bl_data[k], "aether": ae_data[k]})
        passed = sum(1 for c in checks if c["passed"])
        failed = len(checks) - passed
        report = {"wave": 169, "blender": "5.2.2 LTS d13f752e3b9c", "passed": passed, "failed": failed, "checks": checks}
        out_p = os.path.join(ROOT, "mapping", "wave169_parity_report.json")
        with open(out_p, "w", encoding="utf-8") as f:
            json.dump(report, f, indent=2)
        print(json.dumps(report, indent=2))
        sys.exit(0 if failed == 0 else 1)


if __name__ == "__main__":
    main()
